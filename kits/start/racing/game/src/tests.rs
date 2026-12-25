//! What has to stay true, and three tools for whoever changes the numbers of `assets/rules.toml`, a car or a track. They
//! take a minute or more: `cargo test --release fair -- --ignored --nocapture`, and the same with `hands` or `races`.
#![cfg(test)]
use super::bots;
use super::pages::is_open;
use super::race::{self, Entrant, Mode, RULES, Race};
use super::state::{Choice, Command, PODIUM, Score, State};
use crate::kit::car::{Car, Wish};
use crate::kit::driver::{Driver, Racer};
use crate::kit::menus;
use agentengine_game::prelude::*;
use std::collections::{BTreeMap, VecDeque};

/// On the grid of a track, right before the lights.
fn enter(seed: u64, track: &str, class: usize, mode: Mode, pilot: &str) -> Result<(Play<State>, Entity)> {
    let mut play = Play::<State>::scene(seed, "garage")?;
    let choice = Choice { mode, class, track: 0, pilot: pilot.into() };
    play.send(Command::Choose(choice)).send(Command::Menu(menus::Command::Play(track.into())));
    play.until(300, |game| game.race.on && !game.menus.is_paused())?;
    play.send(Command::Skip).step(1);
    let player = race::player(&play.game().world).expect("a player");
    Ok((play, player))
}
/// A race of a cup, with the computer at the wheel of the player too.
fn cup(seed: u64, track: &str, class: usize) -> Result<Play<State>> {
    let (mut play, player) = enter(seed, track, class, Mode::Cup, "oobi")?;
    play.game_mut().world.insert(player, Driver::default());
    Ok(play)
}
fn all_done(game: &State) -> bool {
    game.world.all::<Entrant>().all(|(_, own)| own.done.is_some())
}
fn ways(game: &State) -> Vec<f32> {
    game.world.all::<Racer>().map(|(_, racer)| racer.way).collect()
}

/// Everybody comes around once, in the fastest class.
fn around(track: &str) -> Result<()> {
    let mut play = cup(3, track, RULES.classes.len() - 1)?;
    play.game_mut().race.laps = 1;
    play.until(60 * 80, all_done)?;
    assert!(play.game().race.is_over(), "the page with the result comes");
    assert_eq!(play.game().points().len(), 8);
    Ok(())
}
#[test]
fn all_come_around_the_meadow() -> Result<()> {
    around("meadow")
}
#[test]
fn all_come_around_the_coast() -> Result<()> {
    around("coast")
}
#[test]
fn all_come_around_the_canyon() -> Result<()> {
    around("canyon")
}
#[test]
fn all_come_around_the_lights() -> Result<()> {
    around("lights")
}

#[test]
fn a_saved_race_goes_on_the_same() -> Result<()> {
    let mut play = cup(5, "canyon", 1)?;
    play.step(500);
    let saved = play.game().clone();
    play.step(300);
    let first = ways(play.game());
    *play.game_mut() = saved;
    play.step(300);
    assert_eq!(first, ways(play.game()));
    Ok(())
}

#[test]
fn gas_at_the_third_light_is_a_good_start() -> Result<()> {
    for (from, good) in [(-0.6, true), (-2.4, false)] {
        let (mut play, player) = enter(1, "meadow", 0, Mode::Trial, "oobi")?;
        play.until(600, |game| game.race.clock > from)?;
        play.axis("gas", 1.);
        play.until(600, |game| game.race.clock > 0.1)?;
        let lamp = play.game().world.find("circuit.lights.lamp-3").and_then(|lamp| play.game().world.get(lamp));
        assert!(lamp.is_some_and(|lamp: &Material| lamp.energy > 1.), "the lamps are lit");
        let boost = play.game().world.get::<Car>(player).expect("a car").now.boost;
        assert_eq!((boost > 0., play.game().race.stall > 0.), (good, !good));
    }
    Ok(())
}

/// Behind the jump at 690 metres, high over the land, where the bridge is the only road at that height.
#[test]
fn whoever_flies_off_the_road_keeps_their_way() -> Result<()> {
    let (mut play, player) = enter(1, "canyon", 2, Mode::Practice, "oobi")?;
    let world = &mut play.game_mut().world;
    let mut spot = race::on_road(world, 700., -30.).expect("a road");
    spot.position.y += 6.;
    world.insert(player, spot);
    world.get_mut::<Racer>(player).expect("a racer").way = 700.;
    play.step(20);
    let way = play.game().world.get::<Racer>(player).expect("a racer").way;
    assert!((640. ..760.).contains(&way), "{way}");
    Ok(())
}

#[test]
fn whoever_falls_into_the_sea_is_back_on_the_road_soon() -> Result<()> {
    let (mut play, player) = enter(1, "coast", 0, Mode::Practice, "oobi")?;
    play.until(400, |game| game.race.is_running())?;
    let world = &mut play.game_mut().world;
    let mut spot = race::on_road(world, 230., -14.).expect("a road");
    spot.position.y = 3.;
    world.insert(player, spot);
    world.get_mut::<Racer>(player).expect("a racer").way = 230.;
    play.step(90);
    let game = play.game();
    let (high, beside) =
        (game.world.global(player).origin.y, game.world.get::<Racer>(player).map_or(99., |own| own.beside));
    assert!(high > 5.5 && beside.abs() < 5., "{high} m high and {beside} m beside the road");
    Ok(())
}

/// Two quick presses at the last result led to the garage, and a race that began again counted twice.
#[test]
fn points_count_once_and_the_last_race_leads_to_the_podium() -> Result<()> {
    let (mut play, player) = enter(1, "lights", 0, Mode::Cup, "oobi")?;
    let game = play.game_mut();
    game.world.insert(player, Driver::default());
    (game.round, game.race.laps, game.race.clock) = (RULES.tracks.len() - 1, 1, 0.);
    play.until(60 * 90, |game| game.race.after() > 4.)?;
    let won: u32 = play.game().points().iter().map(|score| score.points).sum();
    assert!(play.game().cup.is_empty() && won == RULES.points.iter().sum::<u32>(), "{won}");
    play.press("enter").step(3).press("enter");
    play.until(400, |game| game.menus.playing == PODIUM && !game.menus.is_paused())?;
    assert_eq!(play.game().cup.iter().map(|score| score.points).sum::<u32>(), won);
    Ok(())
}

#[test]
fn a_place_on_the_podium_opens_the_next_class() -> Result<()> {
    let mut play = Play::<State>::scene(1, "garage")?;
    let score = |pilot: &str, points| Score { pilot: pilot.into(), points };
    play.game_mut().cup = vec![score("vera", 50), score("nova", 40), score("oobi", 30), score("oodi", 20)];
    play.send(Command::Menu(menus::Command::Play(PODIUM.into()))).step(120);
    let medals = play.kept::<Vec<u32>>("medals")?.expect("a medal");
    assert!(is_open(&medals, 1) && !is_open(&medals, 2));
    let world = &play.game().world;
    assert!(world.find("oobi").is_some() && world.find("oodi").is_none(), "the player and the first three stand there");
    Ok(())
}

/// Everybody alone on each track: the seconds of the best lap, and by how much each car is slower than the others.
#[test]
#[ignore = "a tool"]
fn fair() -> Result<()> {
    let pilots = race::pilots(&Play::<State>::scene(1, "garage")?.game().world);
    for (class, about) in RULES.classes.iter().enumerate() {
        let mut sums = vec![0.; pilots.len()];
        for track in &RULES.tracks {
            for (sum, (pilot, _)) in sums.iter_mut().zip(&pilots) {
                let (mut play, player) = enter(1, &track.scene, class, Mode::Practice, pilot)?;
                let game = play.game_mut();
                game.world.insert(player, Driver::default());
                // Nobody has a good or a bad day, and nobody dreams.
                let own = game.world.get_mut::<Entrant>(player).expect("an entrant");
                (own.form, own.calm) = (0., 1e6);
                let times = |game: &State| game.world.get::<Racer>(player).map_or(0, |racer| racer.times.len());
                play.until(60 * 150, |game| times(game) >= 2)?;
                let game = play.game();
                let best = game.world.get::<Racer>(player).and_then(Racer::best).unwrap_or(99.);
                print!("{pilot} {best:6.2}  ");
                *sum += best / game.race.long;
            }
            println!("{}", track.scene);
        }
        let all = sums.iter().sum::<f32>() / sums.len() as f32;
        let shares =
            sums.iter().zip(&pilots).map(|(sum, (pilot, _))| format!("{pilot} {:+.1}%", (sum / all - 1.) * 100.));
        println!("{}: {}\n", about.name, shares.collect::<Vec<_>>().join("  "));
    }
    Ok(())
}

/// Somebody at the wheel who drives as `src/bots.rs` says, sees all some ticks later and decides only every few ticks: a
/// good player and one who is new. `TRACK=coast` tries only that one.
#[test]
#[ignore = "a tool"]
fn hands() -> Result<()> {
    for (class, about) in RULES.classes.iter().enumerate() {
        for track in only() {
            for (who, late, every) in [("good", 4, 8), ("new", 9, 11)] {
                let (mut play, player) = enter(3, &track, class, Mode::Cup, "oobi")?;
                let mut wishes = VecDeque::from(vec![Wish::default(); late]);
                for tick in 0..60 * 240 {
                    let game = play.game();
                    if game.race.is_over() {
                        break;
                    }
                    let last = wishes.back().copied().unwrap_or_default();
                    wishes.push_back(if tick % every == 0 { bots::drive(game, player) } else { last });
                    let wish = wishes.pop_front().unwrap_or_default();
                    let uses = wish.steer.abs() < 0.3
                        && game.world.get::<Entrant>(player).is_some_and(|own| own.item.is_some());
                    play.axis("steer", wish.steer.into()).axis("gas", wish.gas.into());
                    if wish.drift {
                        play.hold("drift")
                    } else {
                        play.release("drift")
                    };
                    if uses {
                        play.press("item");
                    }
                    play.step(1);
                }
                let race = &play.game().race;
                let mine = race.results.iter().find(|line| line.player).map_or(999., |line| line.seconds);
                let first = race.results.first().map_or(0., |line| line.seconds);
                println!(
                    "{:7} {track:7} {who:4} {}. in {mine:6.2} s, the first in {first:6.2}",
                    about.name,
                    race.place()
                );
            }
        }
    }
    Ok(())
}
fn only() -> Vec<String> {
    let only = std::env::var("TRACK").unwrap_or_default();
    RULES.tracks.iter().map(|own| own.scene.clone()).filter(|own| only.is_empty() || *own == only).collect()
}

/// `RACES` of them, 100 without that: nobody gets stuck, on no track and in no class. It tells about each.
#[test]
#[ignore = "a tool"]
fn races() -> Result<()> {
    let count: usize = std::env::var("RACES").ok().and_then(|text| text.parse().ok()).unwrap_or(100);
    let mut wins = BTreeMap::<String, u32>::new();
    let tracks = only();
    for seed in 0..count {
        let (track, class) = (&tracks[seed % tracks.len()], (seed / tracks.len()) % RULES.classes.len());
        let mut play = cup(seed as u64, track, class)?;
        let (mut order, mut passes) = (Vec::new(), 0);
        for _ in 0..600 {
            play.step(30);
            let now = Race::order(&play.game().world);
            passes += now.iter().zip(&order).filter(|(now, before)| now != before).count() / 2;
            order = now;
            if all_done(play.game()) {
                break;
            }
        }
        let game = play.game();
        let mut done: Vec<_> =
            game.world.all::<Entrant>().map(|(_, own)| (own.done.unwrap_or(999.), &own.pilot)).collect();
        done.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (first, winner) = done[0];
        println!(
            "{seed:3} {track:7} {:7} {winner:5} in {first:6.2} s, the second +{:.2}, the last +{:.2}, {passes} passes, {} put back",
            RULES.classes[class].name,
            done[1].0 - first,
            done[7].0 - first,
            game.race.backs
        );
        assert!(done[7].0 < 900., "{} is stuck", done[7].1);
        *wins.entry(winner.clone()).or_default() += 1;
    }
    println!("{wins:?}");
    Ok(())
}
