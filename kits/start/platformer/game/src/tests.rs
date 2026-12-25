//! What must stay true. That every level can be won with all of its stars is the first of them.
#![cfg(test)]

use super::boss::{Does, King};
use super::level::Stage;
use super::pilot;
use super::state::{CAMP, Command, State};
use super::things::{self, Crumbles, Gift, Lock};
use crate::kit::menus::{self, Page};
use crate::kit::platformer::Wish;
use crate::kit::saves::Progress;
use agentengine_game::prelude::*;
use agentengine_game::world::{Maker, Parts};

/// Put the hero there, and wait.
fn put(play: &mut Play<State>, x: f64, y: f64, ticks: u64) -> Result<()> {
    let hero = things::hero(&play.game().world).expect("a hero").0;
    let world = &mut play.game_mut().world;
    world.get_mut::<Transform2>(hero).unwrap().position = Vec2::new(x as f32, y as f32);
    world.get_mut::<Character2>(hero).unwrap().velocity = Vec2::ZERO;
    play.step(ticks);
    Ok(())
}
fn place<T: Component>(play: &Play<State>) -> Vec2 {
    let world = &play.game().world;
    world.all::<T>().next().map(|(one, _)| place_of(world, one)).expect("one of them")
}
fn place_of(world: &World, entity: Entity) -> Vec2 {
    agentengine_game::sprite::global2(world, entity).origin
}

/// The pilot of the bots plays, and takes every star on the way. So a new level proves itself.
#[test]
fn every_level_can_be_won_with_all_stars() -> Result<()> {
    let levels = Play::<State>::new(1)?.game().menus.all().to_vec();
    let play = |scene: &str| -> Result<()> {
        let mut play = Play::<State>::scene(1, scene)?;
        for _ in 0..60 * 240 {
            if let Some(wish) = pilot::wish(play.game(), true).filter(|_| !play.game().menus.is_over()) {
                play.send(Command::Move(wish));
            }
            if play.step(1).game().run.won {
                break;
            }
        }
        let world = &play.game().world;
        let (hero, run) = (things::hero(world).unwrap().1.round(), &play.game().run);
        let stars = world.all::<Gift>().filter(|(_, gift)| **gift == Gift::Star);
        let left: Vec<Vec2> = stars.map(|(star, _)| place_of(world, star).floor()).collect();
        assert!(
            run.won && left.is_empty(),
            "level `{scene}`: won {}, he is at {hero:?}, stars left at {left:?}",
            run.won
        );
        Ok(())
    };
    std::thread::scope(|scope| {
        let games: Vec<_> = levels.iter().map(|level| scope.spawn(|| play(&level.scene))).collect();
        games.into_iter().try_for_each(|game| game.join().expect("the message is above"))
    })
}

#[test]
fn a_mistake_in_a_plan_is_told_with_its_place() {
    let told = |plan: &str| {
        let stands = [("s".to_owned(), "foes-flat/slime".to_owned())].into();
        let stage = Stage { plan: vec!["@\n#".into(), plan.into()], stands, lifts: 2., ..Stage::default() };
        let mut parts = Parts::default();
        stage.make(&mut parts);
        parts.mistakes.iter().map(|one| format!("{}; {}", one.cause, one.fix)).collect::<Vec<_>>().join("\n")
    };
    assert_eq!(told("..s\n###"), "");
    for (plan, cause) in [
        ("..Q\n###", "nobody knows the letter `Q`: picture 2, row 1, column 3"),
        (".@.\n###", "there is a second `@`: picture 2, row 1, column 2"),
        ("[[.\n..]", "this lift goes nowhere: picture 2, row 1, column 1"),
        ("../\n...", "a slope has no ground below it: picture 2, row 1, column 3"),
        (".!.\n###", "there are 1 `!` and 0 `signs`"),
        (".!.\n#.#", "a sign stands on nothing: picture 2, row 1, column 2"),
    ] {
        assert!(told(plan).contains(cause), "{}", told(plan));
    }
}

#[test]
fn keys_locks_and_crumbles() -> Result<()> {
    // A key opens one door, and all that touch each other open together.
    let mut play = Play::<State>::scene(1, "four")?;
    let count = |play: &Play<State>| play.game().world.all::<Lock>().count();
    let (all, lock) = (count(&play), place::<Lock>(&play));
    put(&mut play, f64::from(lock.x) - 1., f64::from(lock.y) + 0.3, 10)?;
    assert_eq!(count(&play), all, "without a key it stays shut");
    play.game_mut().run.keys = 1;
    put(&mut play, f64::from(lock.x) - 1., f64::from(lock.y) + 0.3, 60)?;
    assert_eq!((count(&play), play.game().run.keys), (all - 4, 0));
    // What crumbles gives way under him, and comes back.
    let mut play = Play::<State>::scene(1, "five")?;
    let block = place::<Crumbles>(&play);
    put(&mut play, f64::from(block.x), f64::from(block.y) + 1.25, 20)?;
    assert!(things::hero(&play.game().world).unwrap().1.y > block.y + 1.);
    play.step(80);
    assert!(things::hero(&play.game().world).unwrap().1.y < block.y);
    Ok(())
}

#[test]
fn only_a_dizzy_king_can_be_hurt() -> Result<()> {
    let mut play = Play::<State>::scene(1, "eight")?;
    let king = |play: &Play<State>| play.game().world.first::<King>().map(|(_, king)| king.clone()).unwrap();
    let at = place::<King>(&play);
    for (does, lost) in [(Does::Lands, 0), (Does::Dizzy, 1)] {
        let entity = play.game().world.first::<King>().unwrap().0;
        let world = &mut play.game_mut().world;
        let own = world.get_mut::<King>(entity).unwrap();
        (own.does, own.since, own.home) = (does, 0., Some(at));
        put(&mut play, f64::from(at.x), f64::from(at.y) + 3.4, 24)?;
        assert_eq!(king(&play).lost, lost, "{does:?}");
        assert!(things::hero(&play.game().world).unwrap().1.y > at.y + 2.5, "he jumps off again");
    }
    Ok(())
}

#[test]
fn whoever_falls_comes_back_until_all_tries_are_gone() -> Result<()> {
    let mut play = Play::<State>::scene(1, "one")?;
    let tries = play.step(5).game().run.tries;
    for n in 1..=tries {
        put(&mut play, 20., -6., 1)?;
        play.until(400, |game| game.run.deaths == n)?;
        play.step(100);
    }
    assert_eq!((play.game().menus.page, play.game().run.won), (Page::End, false));
    // Try again, as soon as the numbers stand there.
    play.step(200);
    play.click("end/buttons/retry")?.until(400, |game| !game.menus.is_over())?;
    assert_eq!(play.game().run.tries, tries);
    Ok(())
}

#[test]
fn the_ship_grows_and_flies_home() -> Result<()> {
    // Somebody wins the first level, and comes home through its door.
    let mut play = Play::<State>::scene(1, "one")?;
    let part = play.game().world.all::<things::Gift>().find(|(_, gift)| **gift == things::Gift::Part).unwrap().0;
    let at = play.game().world.get::<Transform2>(part).unwrap().position;
    play.game_mut().run.stars = 0b101;
    put(&mut play, f64::from(at.x), f64::from(at.y), 5)?;
    assert!(play.game().run.won);
    play.send(Command::Menu(menus::Command::Next)).step(300);
    let game = play.game();
    assert_eq!((game.menus.playing.as_str(), game.trip.count(), &game.trip.news), (CAMP, 2, &None));
    let doors =
        game.world.all::<super::camp::Place>().filter(|(_, place)| place.kind == super::camp::Kind::Door).count();
    assert_eq!(doors, game.menus.all().len(), "one `D` in camp.toml for each level of menus.toml");
    let door = game.world.find("level.door-1").and_then(|door| game.world.get::<Transform2>(door)).unwrap().position;
    assert!((things::hero(&game.world).unwrap().1 - door).length() < 2.);
    // The next day it is all still there, and the second door is open.
    play.restart()?.step(5);
    assert_eq!(play.game().trip.count(), 2);
    let kept: Progress = play.kept("progress")?.expect("progress");
    assert!(kept.is_won("one") && kept.levels["two"].open && !kept.is_won("two"));
    // With all parts it flies.
    let mut kept = kept;
    for level in play.game().menus.all().to_vec() {
        kept.levels.entry(level.key().into()).or_default().won = 1;
    }
    play.keep("progress", kept.to_value()).restart()?.send(Command::Menu(menus::Command::Play(CAMP.into()))).step(90);
    let ship =
        play.game().world.find("level.ship-1").and_then(|ship| play.game().world.get::<Transform2>(ship)).unwrap();
    let ship = ship.position;
    put(&mut play, f64::from(ship.x) - 1., f64::from(ship.y) + 0.8, 5)?;
    play.send(Command::Use).step(400);
    assert_eq!(play.game().menus.page, Page::End);
    Ok(())
}

#[test]
fn the_same_keys_give_the_same_game() -> Result<()> {
    let run = || -> Result<u64> {
        let mut play = Play::<State>::scene(7, "two")?;
        for _ in 0..4 {
            play.send(Command::Move(Wish { walk: Vec2::new(1., 0.), jump: true, dash: false })).step(40);
            play.hold("right").step(50).release("right");
        }
        Ok(play.hash())
    };
    assert_eq!(run()?, run()?);
    Ok(())
}
