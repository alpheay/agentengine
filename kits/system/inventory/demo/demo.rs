//! A cellar with things to find, to wear, to eat and to hit with.
use crate::kit::fight::{self, Wish as Blow};
use crate::kit::inventory::{self, Done, Wish as Hand};
use crate::kit::shoot::{self, Wish as Shot};
use crate::kit::third_person::{self, Wish as Move};
use crate::kit::{health, hit, numbers, pickup};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

static THEME: Tuning<Theme> =
    Tuning::new("assets/ui/wood.toml", include_str!("../../../ui/adventure/assets/ui/wood.toml"));

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// What happened with things, newest last.
    pub done: Vec<Done>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Move),
    Look(Gaze),
    Fight(Blow),
    Shoot(Shot),
    /// Open, talk, take: whatever is nearest.
    Use,
    Bag(Hand),
}

impl Game for Demo {
    const NAME: &str = "inventory";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "The Cellar".into();
        settings.theme = Some(&THEME);
        let keys = &mut settings.bindings;
        third_person::keys(keys);
        Blow::keys(keys);
        Shot::keys(keys);
        pickup::keys(keys);
        Hand::keys(keys);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let scene = start.scene.clone().unwrap_or("system/inventory".into());
        Ok(Self { world: start.load(&scene)?, physics: Physics::default(), done: Vec::new() })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Hand::read(&self.world, input).into_iter().map(Command::Bag));
        if inventory::is_open(&self.world) {
            return;
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Move::read(&self.world, input).map(Command::Move));
        // One button strikes with a sword and shoots with a bow.
        if inventory::shoots(&self.world) {
            send.extend(Shot::read(&self.world, input).map(Command::Shoot));
        } else {
            send.extend(Blow::read(&self.world, input).map(Command::Fight));
        }
        if input.pressed("use") {
            send.push(Command::Use);
        }
    }
    fn mouse(&self) -> Mouse {
        if inventory::is_open(&self.world) { Mouse::Visible } else { Mouse::Captured }
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Fight(wish) => wish.give(&mut self.world),
                Command::Shoot(wish) => wish.give(&mut self.world),
                Command::Bag(wish) => wish.give(&mut self.world),
                Command::Use => {
                    let hero = self.world.find("hero");
                    hero.and_then(|hero| pickup::touch(&mut self.world, hero));
                }
            }
        }
        if !inventory::is_paused(&self.world) {
            let told = third_person::step(&mut self.world, step);
            step.physics(&mut self.world, &mut self.physics);
            third_person::show(&mut self.world, step, &told);
            let mut hits = fight::step(&mut self.world, step, &self.physics);
            hits.extend(shoot::step(&mut self.world, step, &self.physics));
            hits.extend(health::step(&mut self.world));
            hit::show(&mut self.world, step, &hits);
            numbers::show(&mut self.world, step.tick, &hits);
        }
        self.done.extend(inventory::step(&mut self.world, step));
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn draw(&self, frame: &mut Frame) {
        if !inventory::is_open(&self.world) {
            numbers::draw(&self.world, frame);
            shoot::draw(&self.world, frame);
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let mut wishes = Vec::new();
        if let Some(hero) = self.world.find("hero").filter(|_| !inventory::is_open(&self.world)) {
            pickup::prompt(&self.world, hero, ui);
        }
        inventory::bar(&self.world, ui, &mut wishes);
        inventory::ui(&self.world, ui, &mut wishes);
        send.extend(wishes.into_iter().map(Command::Bag));
    }
}

#[cfg(test)]
use crate::kit::inventory::{At, Bag, Deed, Items, No, Open, Thing};
#[cfg(test)]
use crate::kit::{moves, shoot::Gun};

/// A bag with these things, and what all things are.
#[cfg(test)]
fn bag(places: u32, things: &[(&str, u32)]) -> (Bag, Items) {
    let play = Play::<Demo>::scene(1, "empty").or_else(|_| Play::<Demo>::new(1)).unwrap();
    let things = things.iter().map(|(name, count)| Thing::new(*name, *count)).collect();
    (Bag { places, things, ..Bag::default() }, inventory::items(&play.game().world))
}
#[cfg(test)]
fn list(bag: &Bag) -> Vec<(&str, u32)> {
    bag.things.iter().map(|thing| (thing.item.as_str(), thing.count)).collect()
}
#[cfg(test)]
fn hero(play: &Play<Demo>) -> (&World, Entity, &Bag) {
    let world = &play.game().world;
    let (hero, bag) = inventory::player(world).unwrap();
    (world, hero, bag)
}
/// The hero has exactly these things and stands there.
#[cfg(test)]
fn with(things: &[(&str, u32)], at: [f32; 2]) -> Result<Play<Demo>> {
    let mut play = Play::<Demo>::new(1)?;
    play.step(2);
    let world = &mut play.game_mut().world;
    let hero = world.find("hero").unwrap();
    world.get_mut::<Transform>(hero).unwrap().position = Vec3::new(at[0], 0.05, at[1]);
    let own = world.get_mut::<Bag>(hero).unwrap();
    own.things = things.iter().map(|(name, count)| Thing::new(*name, *count)).collect();
    play.step(2);
    Ok(play)
}

#[test]
fn a_bag_stacks_splits_sorts_and_says_why_not() {
    let (mut own, items) = bag(3, &[("arrows", 50)]);
    assert_eq!(own.put(&items, Thing::new("arrows", 100)), 0);
    assert_eq!(list(&own), [("arrows", 60), ("arrows", 60), ("arrows", 30)]);
    assert_eq!((own.put(&items, Thing::new("arrows", 40)), own.put(&items, Thing::new("sword", 1))), (10, 1));
    assert_eq!(own.why_not(&items, &Thing::new("sword", 1)), No::Room);
    assert_eq!((own.split(0), own.take("arrows", 181)), (Err(No::Room), Err(No::Nothing)));
    own.take("arrows", 130).unwrap();
    assert_eq!(list(&own), [("arrows", 50)]);
    own.split(0).unwrap();
    assert_eq!((own.shift(&items, 1, 2, 5), list(&own)[1..].to_vec()), (Ok(()), vec![("arrows", 20), ("arrows", 5)]));
    assert_eq!((own.shift(&items, 2, 0, 0), own.shift(&items, 0, 3, 0)), (Ok(()), Err(No::Room)));
    assert_eq!(list(&own), [("arrows", 30), ("arrows", 20)]);

    let (mut own, items) = bag(9, &[("apple", 2), ("", 0), ("gem", 1), ("sword", 1), ("apple", 3), ("rapier", 1)]);
    own.sort(&items);
    assert_eq!(list(&own), [("rapier", 1), ("sword", 1), ("apple", 5), ("gem", 1)]);
    assert_eq!(own.counts().into_values().collect::<Vec<_>>(), [5, 1, 1, 1]);
    // By weight, by kind, and money in the purse.
    (own.most_weight, own.player) = (10., true);
    assert_eq!((own.put(&items, Thing::new("steak", 9)), own.why_not(&items, &Thing::new("axe", 1))), (6, No::Heavy));
    assert_eq!((own.put(&items, Thing::new("coin", 5000)), own.count("coin"), list(&own).len()), (0, 5000, 5));
    own.only = vec!["food".into()];
    assert_eq!(own.why_not(&items, &Thing::new("gem", 1)), No::Kind);
}

#[test]
fn what_is_worn_changes_places_and_loses_nothing() {
    let (mut own, items) = bag(3, &[("greatsword", 1), ("round-shield", 1), ("sword", 1)]);
    assert_eq!((own.wear(&items, 2, None), own.wear(&items, 1, None)), (Ok("hand".into()), Ok("other".into())));
    own.wear(&items, 0, None).unwrap();
    assert_eq!((list(&own), own.wears_at("greatsword")), (vec![("sword", 1), ("round-shield", 1)], Some("hand")));
    // The shield needs the hand of the greatsword, and a hat fits no hand.
    own.wear(&items, 1, None).unwrap();
    assert_eq!((own.worn.len(), own.find("greatsword")), (1, Some(1)));
    assert_eq!((own.wear(&items, 0, Some("head")), own.wear(&items, 2, None)), (Err(No::Fits), Err(No::Nothing)));
    // Two rings have a place each. The third takes that of the first.
    let (mut own, items) = bag(3, &[("ruby-ring", 1), ("emerald-ring", 1), ("ruby-ring", 1)]);
    let places = [0, 1, 2].map(|place| own.wear(&items, place, None).unwrap());
    assert_eq!(
        (places, list(&own)),
        (["ring", "ring-2", "ring"].map(str::to_owned), vec![("", 0), ("", 0), ("ruby-ring", 1)])
    );
    // Nobody takes off a backpack that is needed.
    let (mut own, items) = bag(8, &[("sword", 1); 8]);
    own.worn.insert("back".into(), Thing::new("backpack", 1));
    let before = own.clone();
    assert_eq!((own.take_off(&items, "back", None), &own), (Err(No::Room), &before));
    own.things.truncate(1);
    assert_eq!((own.take_off(&items, "back", None), list(&own)), (Ok(()), vec![("sword", 1), ("backpack", 1)]));
}

#[test]
fn between_two_bags_nothing_is_lost() {
    let (mut own, items) = bag(2, &[("apple", 15), ("sword", 1)]);
    let mut chest = Bag { places: 2, things: vec![Thing::new("apple", 12), Thing::new("axe", 1)], ..Bag::default() };
    let all = |a: &Bag, b: &Bag| ["apple", "sword", "axe"].map(|name| a.count(name) + b.count(name));
    let before = all(&own, &chest);
    assert_eq!(inventory::pass(&mut own, &mut chest, &items, 0, None, 0), Ok(8));
    assert_eq!(inventory::pass(&mut own, &mut chest, &items, 1, None, 0), Err(No::Room));
    // Onto something else both change places, if both may.
    assert_eq!(inventory::pass(&mut own, &mut chest, &items, 1, Some(1), 0), Ok(1));
    assert_eq!((list(&own), list(&chest)), (vec![("apple", 7), ("axe", 1)], vec![("apple", 20), ("sword", 1)]));
    chest.only = vec!["food".into()];
    assert_eq!(inventory::pass(&mut own, &mut chest, &items, 1, Some(1), 0), Err(No::Kind));
    own.most_weight = 5.;
    assert_eq!(inventory::pass(&mut chest, &mut own, &items, 1, None, 0), Err(No::Heavy));
    assert_eq!(all(&own, &chest), before);
}

#[test]
fn what_is_worn_is_seen_and_changes_numbers_and_back() -> Result<()> {
    let mut play =
        with(&[("greatsword", 1), ("helmet", 1), ("boots", 1), ("ruby-ring", 1), ("amulet", 1)], [9., -11.7])?;
    let numbers = |play: &Play<Demo>| {
        let read = |path: &str| play.get(&format!("world/hero/{path}")).unwrap();
        ["health/armour", "health/most", "fighter/harm", "third_person/legs/run"].map(read)
    };
    let before = numbers(&play);
    for place in 0..5 {
        play.send(Command::Bag(Hand::Use(At::Bag(place))));
    }
    play.step(2);
    let (world, hero, own) = self::hero(&play);
    let figure = moves::figure(world, hero).unwrap();
    assert_eq!((own.worn.len(), play.value("world/hero.head/attached/bone")?), (5, json!("head")));
    assert_eq!(world.get::<Animator>(figure).unwrap().graph, "brute");
    assert_eq!(play.get("world/hero.hand/blade/harm")?, 38.);
    let after = numbers(&play);
    assert!(after[0] == before[0] + 4. && after[1] == before[1] + 20. && after[3] > before[3] * 1.1, "{after:?}");
    // It hits as hard as it says, without the armour of the dummy.
    play.press("strike").step(60);
    assert_eq!(play.get("world/dummy/health/lost")?, 36.);
    // A level up in between stays.
    let most = before[1] + 20. + 10.;
    play.set("world/hero/health/most", most)?;
    for place in ["hand", "head", "feet", "ring", "neck"] {
        play.send(Command::Bag(Hand::Use(At::Worn(place.into()))));
    }
    play.step(2);
    assert_eq!(numbers(&play), [before[0], before[1] + 10., before[2], before[3]]);
    assert!(play.game().world.find("hero.head").is_none());
    play.check()
}

#[test]
fn a_potion_works_after_a_moment_and_an_early_second_one_waits() -> Result<()> {
    let mut play = with(&[("healing-potion", 2), ("speed-potion", 1)], [9., -5.])?;
    play.set("world/hero/bag/quick", json!(["speed-potion", "healing-potion"]))?;
    let run = play.get("world/hero/third_person/legs/run")?;
    play.press("quick-2").step(10).press("quick-1").step(10);
    assert_eq!((play.get("world/hero/health/lost")?, self::hero(&play).2.count("healing-potion")), (35., 2));
    play.step(40);
    assert_eq!((play.get("world/hero/health/lost")?, self::hero(&play).2.count("healing-potion")), (0., 1));
    play.step(100);
    assert!(play.get("world/hero/third_person/legs/run")? > run * 1.3);
    // Nobody drinks for nothing.
    play.press("quick-2").step(60);
    assert_eq!(play.game().done.last().unwrap().what, Deed::Refused(No::Needless));
    play.step(20 * 60);
    assert_eq!(play.get("world/hero/third_person/legs/run")?, run);
    Ok(())
}

#[test]
fn a_chest_wants_its_key_and_shuts_when_one_walks_away() -> Result<()> {
    let mut play = with(&[("", 0)], [12.2, -9.])?;
    play.press("use").step(3);
    assert!(play.game().done.iter().any(|done| done.what == Deed::Refused(No::Locked)));
    play.set("world/hero/bag/things", json!(["gold-key"]))?;
    play.press("use").step(20);
    let chest = play.game().world.find("chest").unwrap();
    assert_eq!((&self::hero(&play).2.open, self::hero(&play).2.count("gold-key")), (&Open::With(chest), 0));
    // Something new goes on by itself, where nothing is worn.
    play.act("bag/slot-1005", "double_click", ())?.step(2);
    assert_eq!(self::hero(&play).2.wears_at("ruby-ring"), Some("ring"));
    play.click("bag/all")?.step(2);
    let (world, _, own) = self::hero(&play);
    assert_eq!((own.count("coin"), own.places, &own.open), (57, 30, &Open::Shut));
    let is_empty = world.get::<Bag>(chest).unwrap().is_empty();
    assert!(is_empty && world.has::<agentengine_game::Hidden>(world.find("chest.gold").unwrap()));
    play.press("use").step(5);
    assert!(inventory::is_open(&play.game().world));
    play.set("world/hero/transform/position", json!([9, 0, -9]))?;
    play.step(2);
    assert!(!inventory::is_open(&play.game().world));
    play.check()
}

#[test]
fn a_bow_takes_its_arrows_out_of_the_bag() -> Result<()> {
    let mut play = with(&[("bow", 1), ("arrows", 2)], [9., -8.])?;
    play.send(Command::Bag(Hand::Use(At::Bag(0)))).step(20);
    for left in [1, 0, 0] {
        play.hold("shoot").step(45).release("shoot").step(40);
        assert_eq!(self::hero(&play).2.count("arrows"), left);
    }
    let world = &play.game().world;
    assert_eq!(world.get::<Gun>(world.find("hero.hand").unwrap()).unwrap().harm, 26.);
    // A torch was made for the right hand. The left one holds it upright too, and lets the bow go.
    play.set("world/hero/bag/things", json!(["torch"]))?;
    play.send(Command::Bag(Hand::Use(At::Bag(0)))).step(30);
    let world = &play.game().world;
    let high = |name: &str| world.global(world.find(name).unwrap()).origin.y;
    assert!(high("hero.other.fire") > high("hero.other") + 0.2 && world.find("hero.hand").is_none());
    Ok(())
}

#[test]
fn what_is_dropped_lies_before_one_and_can_be_taken_again() -> Result<()> {
    let mut play = with(&[("gem", 3)], [9., -5.])?;
    play.send(Command::Bag(Hand::Drop { from: At::Bag(0), count: 2 })).step(60);
    let lies = |play: &Play<Demo>| {
        let mut all = play.game().world.all::<pickup::Pickup>();
        all.find(|(_, own)| own.what == "gem").map(|(it, own)| (play.game().world.global(it).origin, own.count))
    };
    let (at, count) = lies(&play).unwrap();
    assert!(count == 2 && self::hero(&play).2.count("gem") == 1 && at.z() < -5.5, "{at:?}");
    play.set("world/hero/transform/position", json!([9, 0, -2.5]))?;
    play.step(5).set("world/hero/transform/position", json!([9, 0, -5.8]))?;
    play.step(60);
    assert_eq!((self::hero(&play).2.count("gem"), lies(&play)), (3, None));
    Ok(())
}

/// A flat game that walks with the cross and has a journal.
#[test]
fn the_keys_of_a_bag_go_with_those_of_others() {
    let mut keys = Bindings::default();
    keys.axis("right", ["a/d", "pad left x", "pad left/pad right"])
        .axis("up", ["s/w", "pad left y", "pad down/pad up"]);
    keys.action("journal", ["j", "pad select"]);
    Hand::keys(&mut keys);
    assert_eq!((keys.axes()["right"].len(), keys.axes()["up"].len()), (2, 2));
    assert_eq!((&keys.actions()["journal"][1], &keys.actions()["bag"][2]), (&"pad down".into(), &"pad select".into()));
}

#[test]
fn the_page_works_with_mouse_keys_and_gamepad() -> Result<()> {
    let mut play = with(&[("sword", 1), ("apple", 4), ("bread", 1), ("journal", 1)], [9., -5.])?;
    play.press("i").step(2);
    play.act("bag/slot-0", "double_click", ())?.step(2);
    assert_eq!(self::hero(&play).2.wears_at("sword"), Some("hand"));
    play.act("bag/slot-1", "drag_to", "bag/slot-3003")?.act("bag/slot-2", "drag_to", "bag/ground")?.step(2);
    let own = self::hero(&play).2;
    assert_eq!((own.quick[3].as_str(), own.count("bread")), ("apple", 0));
    // The mouse turns the figure to its side, and lets it go.
    let turned = play.get("world/hero/bag/turned")?;
    play.act("bag/figure", "hover", ())?.hold("mouse left").step(2);
    play.act("bag/slot-2001", "hover", ())?.step(20).release("mouse left").step(2);
    play.act("bag/figure", "hover", ())?.step(2);
    let way = play.get("world/hero/bag/turned")? - turned;
    assert!((-175. ..-160.).contains(&way), "{way} degrees");
    // The world went on. With `pauses` it waits.
    play.press("i").step(2);
    assert_eq!(self::hero(&play).2.open, Open::Shut);
    play.set("world/hero/bag/pauses", true)?;
    // A gamepad takes a thing up, puts it down, and opens the menu.
    play.press("pad select").step(2);
    assert!(inventory::is_paused(&play.game().world));
    for button in ["pad right", "pad south", "pad down", "pad south"] {
        play.press(button).step(2);
    }
    assert_eq!(self::hero(&play).2.find("apple"), Some(8));
    play.press("pad west").step(2);
    assert!(play.shows("Split")?, "{}", play.ui()?);
    play.press("pad east").step(1).press("pad east").step(2);
    assert_eq!(self::hero(&play).2.open, Open::Shut);
    // A book is read.
    let place = self::hero(&play).2.find("journal").unwrap();
    play.send(Command::Bag(Hand::Use(At::Bag(place)))).step(2);
    assert!(play.shows("The third stone turns")?);
    play.check()
}
