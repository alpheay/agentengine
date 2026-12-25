//! What has to stay true. `agentengine test` runs it, with the scripts of the folder `tests`.
#![cfg(test)]
use super::race::{Flyer, RULES};
use super::state::State;
use crate::kit::flight::{Flight, Wish};
use agentengine_game::math::real;
use agentengine_game::prelude::*;

/// From the title into a race.
fn begin(course: &str, class: usize) -> Result<(Play<State>, Entity)> {
    let mut play = Play::<State>::new(1)?;
    play.step(30).click("title/entries/race")?.step(30);
    play.click(&format!("levels/class/{}", RULES.classes[class].name.to_lowercase()))?.step(2);
    play.click(&format!("levels/all/{course}"))?;
    play.until(3000, |game| game.race.player.is_some() && !game.menus.is_paused())?;
    let player = play.game().race.player.expect("a player");
    Ok((play, player))
}
fn flyer(play: &Play<State>, who: Entity) -> Flyer {
    play.game().world.get::<Flyer>(who).expect("a flyer").clone()
}
fn tank(play: &Play<State>, who: Entity) -> f32 {
    play.game().world.get::<Flight>(who).expect("a ship").now.tank
}
/// The computer flies the ship of the player too, until all are home. What comes back is a line for a table.
fn fly(course: &str, class: usize, laps: Option<u32>) -> Result<String> {
    let (mut play, player) = begin(course, class)?;
    let game = play.game_mut();
    (game.race.player, game.race.laps) = (None, laps.unwrap_or(game.race.laps));
    game.world.get_mut::<Flight>(player).expect("a ship").player = false;
    play.until(60 * 300, |game| game.world.all::<Flyer>().all(|(_, flyer)| flyer.done.is_some()))?;
    let mut line = format!("{course:8} {:6} {:.0} m", RULES.classes[class].name, play.game().race.way.long);
    for (_, Flyer { pilot, done, missed, crashes, .. }) in play.game().world.all::<Flyer>() {
        line += &format!(" | {} {:.1} s, {missed} missed, {crashes} crashes", pilot.name, done.unwrap_or(0.));
    }
    Ok(line)
}

/// The courses on the page of the title.
fn all() -> Result<Vec<String>> {
    Ok(Play::<State>::new(1)?.game().menus.all().iter().map(|level| level.scene.clone()).collect())
}

#[test]
fn everybody_comes_around_every_course() -> Result<()> {
    std::thread::scope(|threads| {
        let all: Vec<_> = all()?.into_iter().map(|course| threads.spawn(move || fly(&course, 1, Some(1)))).collect();
        all.into_iter().try_for_each(|one| one.join().expect("a race").map(|line| println!("{line}")))
    })
}

/// Three people with keys, who look at the next ring: how many ticks late they are, how far beside its middle they aim (1
/// is the ring itself), and for how much of the time they think of the boost.
const HANDS: [(&str, usize, f64, f64); 3] =
    [("beginner", 15, 0.7, 0.2), ("average", 10, 0.5, 0.5), ("good", 5, 0.25, 1.)];

/// A whole race of one of them. What comes back is its place, and a line for a table.
fn race(course: &str, class: usize, (name, late, beside, boosts): (&str, usize, f64, f64)) -> Result<(usize, String)> {
    let (mut play, player) = begin(course, class)?;
    let mut wishes = std::collections::VecDeque::from(vec![Wish::default(); late]);
    while !play.game().race.is_over(&play.game().world) && play.game().race.clock < 400. {
        let race = &play.game().race;
        let line = Vec2::new(real::cos(race.clock * 0.7) as f32, real::sin(race.clock * 1.1) as f32);
        let thinks = (race.clock * 0.21).fract() < boosts;
        let far = f64::from(race.radius) * beside;
        let (world, own) = (&play.game().world, flyer(&play, player));
        let (ship, place) =
            (world.get::<Flight>(player).expect("a ship"), world.get::<Transform>(player).expect("a place"));
        // Right before a ring they look at the one after it.
        let next = own.next + usize::from(race.metres(own.next) - own.way < 16.);
        let goal = race.way.spot(race.metres(next), line * far).position;
        let boost = race.wish(world, player, Vec2::ZERO, thinks).is_some_and(|wish| wish.boost);
        wishes.push_back(Wish { boost, ..ship.toward(place, goal) });
        let wish = wishes.pop_front().unwrap_or_default();
        // A key is down or not.
        let key = |turn: f32| if turn.abs() > 0.3 { f64::from(turn.signum()) } else { 0. };
        play.axis("steer", key(wish.turn.y)).axis("climb", key(wish.turn.x));
        if wish.boost { play.hold("boost") } else { play.release("boost") }.step(1);
    }
    let (game, Flyer { done, missed, crashes, perfect, .. }) = (play.game(), flyer(&play, player));
    let (place, class, seconds) = (game.race.place(), &RULES.classes[class].name, done.unwrap_or(999.));
    let gaps = game.race.gaps(&game.world);
    let line = format!("{seconds:.1} s, {missed} missed, {crashes} crashes, {perfect} in the middle | {gaps}");
    Ok((place, format!("{course:8} {class:6} {name:8} {place}. {line}")))
}

/// For whoever changes a course or a number: `COURSE=belt cargo test courses -- --ignored --nocapture`.
#[test]
#[ignore = "a tool"]
fn courses() -> Result<()> {
    let only = std::env::var("COURSE").unwrap_or_default();
    for course in all()?.iter().filter(|course| only.is_empty() || only == **course) {
        std::thread::scope(|threads| {
            let races = (0..RULES.classes.len()).flat_map(|class| HANDS.map(|hand| (class, hand)));
            let all: Vec<_> = races.map(|(class, hand)| threads.spawn(move || race(course, class, hand))).collect();
            all.into_iter().try_for_each(|one| one.join().expect("a race").map(|(_, line)| println!("{line}")))
        })?;
    }
    Ok(())
}

#[test]
fn rings_fill_the_boost_and_whoever_is_lost_comes_back() -> Result<()> {
    let (mut play, player) = begin("valley", 0)?;
    play.until(600, |game| game.race.clock > 0.)?;
    play.game_mut().world.get_mut::<Flight>(player).expect("a ship").now.tank = 0.2;
    play.until(300, |game| game.world.get::<Flyer>(player).is_some_and(|flyer| flyer.next == 1))?;
    assert_eq!((flyer(&play, player).perfect, flyer(&play, player).missed), (1, 0), "all are flown to the start");
    assert!(tank(&play, player) > 0.7);
    // Far away from the way, and below the lake.
    play.game_mut().world.get_mut::<Transform>(player).expect("a place").position += Vec3::new(150., 60., 0.);
    play.step(150);
    let far = play.game().world.global(player).origin - play.game().race.way.at(flyer(&play, player).way).0;
    assert!(far.length() < 40., "{far:?}");
    Ok(())
}

#[test]
fn whoever_steers_wins_and_nobody_wins_without_hands() -> Result<()> {
    let (mut play, _) = begin("valley", 0)?;
    play.game_mut().race.laps = 1;
    play.until(60 * 200, |game| game.race.is_over(&game.world))?;
    assert_eq!(play.game().race.place(), 4, "the rings help, and do not fly");
    let (place, line) = race("station", 0, HANDS[2])?;
    assert_eq!(place, 1, "{line}");
    Ok(())
}

#[test]
fn the_slipstream_of_somebody_fills_the_boost() -> Result<()> {
    let (mut play, player) = begin("frost", 1)?;
    play.until(600, |game| game.race.clock > 0.5)?;
    let State { world, race, .. } = play.game_mut();
    let way = world.get::<Flyer>(race.order[0]).expect("a flyer").way - 30.;
    crate::kit::flight::put(world, player, race.way.spot(way, Vec2::ZERO), 50.);
    world.get_mut::<Flyer>(player).expect("a flyer").way = way;
    world.get_mut::<Flight>(player).expect("a ship").now.tank = 0.2;
    play.step(45);
    // `fill` alone gives 0.09 in that time.
    assert!(play.game().race.pulls && tank(&play, player) > 0.4, "{}", tank(&play, player));
    Ok(())
}

#[test]
fn a_saved_race_goes_on_the_same() -> Result<()> {
    let (mut play, player) = begin("belt", 1)?;
    play.step(400);
    let saved = play.game().clone();
    play.step(300);
    let first = flyer(&play, player);
    *play.game_mut() = saved;
    play.step(300);
    assert_eq!(first, flyer(&play, player));
    Ok(())
}
