//! The game is played from its first word to its last one, by somebody who knows the way (`bot.rs`). Beside that stand
//! the rules that shall stay, and all names in the maps.
#![cfg(test)]
use super::bot::plan;
use super::maps::Door;
use super::state::{Command, State};
use super::works::{Chest, Gate};
use crate::kit::health::Health;
use crate::kit::inventory::{self, At, Bag, Thing, Wish as Hand};
use crate::kit::menus::{End, Page};
use crate::kit::quest;
use crate::kit::shop::Wish as Trade;
use agentengine_game::Play;
use agentengine_game::prelude::*;
use std::collections::{BTreeSet, VecDeque};

/// Hands that do what the plan says, every so many ticks and so many ticks late, as those of a person.
pub struct Hands {
    every: u64,
    late: u64,
    ticks: u64,
    held: String,
    thoughts: VecDeque<(u64, super::bot::Plan)>,
}
impl Hands {
    pub fn new(every: u64, late: u64) -> Self {
        Self { every, late, ticks: 0, held: String::new(), thoughts: VecDeque::new() }
    }
    pub fn step(&mut self, play: &mut Play<State>) {
        if self.ticks.is_multiple_of(self.every) {
            self.thoughts.push_back((self.ticks + self.late, plan(play.game())));
        }
        let ripe = self.thoughts.front().is_some_and(|(at, _)| *at <= self.ticks);
        if let Some((_, plan)) = ripe.then(|| self.thoughts.pop_front()).flatten() {
            if !plan.click.is_empty() {
                // The button may be gone already.
                let _ = play.click(&plan.click);
            }
            play.axis("right", plan.walk.x.into()).axis("up", plan.walk.y.into());
            let key = plan.press.unwrap_or_default();
            if key != self.held {
                if !self.held.is_empty() {
                    play.release(&self.held);
                }
                if !key.is_empty() {
                    play.hold(&key);
                }
                self.held = key;
            }
        }
        play.step(1);
        self.ticks += 1;
    }
    /// Until it is so, for so many seconds at most.
    fn play(&mut self, play: &mut Play<State>, seconds: u64, is_so: impl Fn(&State) -> bool) -> Result<()> {
        for _ in 0..seconds * 60 {
            if is_so(play.game()) {
                return Ok(());
            }
            self.step(play);
        }
        let game = play.game();
        let (map, room, at) = (&game.trip.map, &game.trip.room, game.stands().map(|(_, at)| at));
        let tasks = game.quests.all.iter().map(|(name, own)| format!("{name} {:?}", own.done)).collect::<Vec<_>>();
        Err(Fault::new(format!("not after {seconds} seconds: {map} {room} {at:?}, {}", tasks.join(", "))))
    }
}

pub fn is_won(state: &State) -> bool {
    state.menus.outcome.as_ref().is_some_and(|own| own.end == End::Won)
}

/// A game that has begun, with the first talk behind it, and with these things in the bag.
fn begun(map: &str, things: &[(&str, u32)]) -> Result<Play<State>> {
    let mut play = Play::<State>::new(1)?;
    play.step(2).click("title/entries/play")?;
    play.until(200, |game| game.dialogue.holds())?;
    play.send(Command::Go(map.into())).step(1);
    play.game_mut().dialogue.now = None;
    play.until(200, |game| game.trip.map == map.split('/').next().unwrap_or(map) && !game.waits())?;
    let who = play.game().player().ok_or_else(|| Fault::new("nobody is there"))?;
    let items = inventory::items(&play.game().world);
    let bag = play.game_mut().world.get_mut::<Bag>(who).ok_or_else(|| Fault::new("he has no bag"))?;
    for (name, count) in things {
        bag.put(&items, Thing::new(*name, *count));
    }
    Ok(play)
}

#[test]
fn it_can_be_played_to_its_end() -> Result<()> {
    let mut play = Play::<State>::new(3)?;
    Hands::new(8, 4).play(&mut play, 900, is_won)?;
    let game = play.game();
    assert!(game.trip.done.contains("temple/great-door"), "{:?}", game.trip.done);
    let open = game.quests.all.iter().filter(|(_, own)| own.state != quest::State::Done).map(|(name, _)| name.as_str());
    assert_eq!(open.collect::<Vec<_>>(), ["noodles"], "all tasks that he takes count at the end");
    let faults: Vec<_> = play.log().into_iter().filter(|line| line.starts_with("error")).collect();
    assert!(faults.is_empty(), "{faults:#?}");
    Ok(())
}

/// The same again, from a recording and from a saved game.
#[test]
fn it_goes_on_in_the_same_way() -> Result<()> {
    let mut play = Play::<State>::new(5)?;
    let mut hands = Hands::new(8, 4);
    hands.play(&mut play, 30, |game| game.quests.all.contains_key("round"))?;
    (0..300).for_each(|_| hands.step(&mut play));
    play.check()
}

#[test]
fn a_fall_is_forgiven() -> Result<()> {
    let mut play = begun("wood/village", &[("sword", 1)])?;
    let harm = |play: &Play<State>| play.get("world/racoon-1/enemy_flat/harm");
    let before = harm(&play)?;
    // The save comes after the tick that asks for it.
    play.step(30);
    play.set("world/player/health/lost", 999.)?;
    play.until(300, |game| game.menus.page == Page::End)?;
    assert_eq!(play.game().menus.outcome.as_ref().map(|own| own.end), Some(End::Lost));
    play.step(60).click("end/buttons/retry")?;
    play.until(300, |game| game.menus.page != Page::End && game.falls == 1 && !game.waits())?;
    let game = play.game();
    let left = game.player().and_then(|who| game.world.get::<Health>(who)).map(Health::share);
    assert_eq!((game.trip.map.as_str(), left), ("wood", Some(1.)));
    assert!(harm(&play)? < before, "it is not easier after a fall");
    Ok(())
}

#[test]
fn what_is_bought_is_paid_and_worn() -> Result<()> {
    let mut play = begun("shop/tam", &[("coin", 95)])?;
    play.send(Command::Shop).step(5);
    let ware = |name: &str, play: &Play<State>| {
        let shop = play.game().world.find("tam").and_then(|it| play.game().world.get::<Bag>(it));
        shop.and_then(|bag| bag.things.iter().position(|thing| thing.item == name)).map(|place| place as u32)
    };
    let place = ware("poncho", &play).ok_or_else(|| Fault::new("Tam has no poncho"))?;
    play.send(Command::Trade(Trade::Buy { place, count: 1 })).step(5);
    let bag = |play: &Play<State>| {
        play.game().player().and_then(|who| play.game().world.get::<Bag>(who).cloned()).unwrap_or_default()
    };
    assert_eq!((bag(&play).count("coin"), bag(&play).count("poncho")), (65, 1));
    play.send(Command::Trade(Trade::Shut)).step(30);
    let place = bag(&play).things.iter().position(|thing| thing.item == "poncho").unwrap_or(99) as u32;
    play.send(Command::Bag(Hand::Use(At::Bag(place)))).step(5);
    assert!(bag(&play).worn.contains_key("back"), "{:?}", bag(&play).worn);
    assert_eq!(play.get("world/player/health/armour")?, 3.);
    Ok(())
}

/// All maps that one can come to: their doors, chests, locks, and what gates wait for.
#[test]
fn all_names_in_the_maps_are_there() -> Result<()> {
    let mut play = begun("village", &[])?;
    let mut maps = BTreeSet::from(["village".to_owned()]);
    let (mut seen, mut names, mut doors, mut wrong) = (BTreeSet::new(), BTreeSet::new(), Vec::new(), Vec::new());
    while let Some(map) = maps.pop_first() {
        play.send(Command::Go(format!("{map}/player"))).step(1);
        play.until(300, |game| game.trip.map == map && game.trip.goes.is_none())
            .map_err(|fault| fault.fix(play.log().pop().unwrap_or_default()))?;
        let world = &play.game().world;
        let items = inventory::items(world);
        names.extend(world.entities().map(|it| format!("{map}/{}", world.label(it))));
        for (it, door) in world.all::<Door>() {
            let to = door.to.split('/').next().unwrap_or_default();
            if to != map && !seen.contains(to) {
                maps.insert(to.to_owned());
            }
            doors.push((map.clone(), world.label(it), door.to.clone()));
        }
        let holds = world.all::<Chest>().flat_map(|(it, own)| own.holds.keys().map(move |name| (it, name)));
        let locks = world.all::<Gate>().filter(|(_, own)| !own.lock.is_empty()).map(|(it, own)| (it, &own.lock));
        for (it, name) in holds.chain(locks).filter(|(_, name)| !items.contains_key(*name)) {
            wrong.push(format!("{map}.toml: `{}` names `{name}`, and assets/items has none", world.label(it)));
        }
        let gates = world.all::<Gate>().map(|(it, own)| (it, &own.when));
        for (it, when) in gates.chain(world.all::<Chest>().map(|(it, own)| (it, &own.when))) {
            let parts = when.split(' ').filter_map(|word| word.split_once('/')).map(|(who, _)| who);
            for who in parts.filter(|who| world.find(who).is_none()) {
                wrong.push(format!("{map}.toml: `{}` waits for `{who}`, and nobody is called so", world.label(it)));
            }
        }
        seen.insert(map);
    }
    for (map, door, to) in doors.into_iter().filter(|(_, _, to)| !names.contains(to)) {
        wrong.push(format!("{map}.toml: `{door}` goes to `{to}`, and nothing there is called so"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(seen.contains("temple"), "{seen:?}");
    Ok(())
}
