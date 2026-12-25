//! What has to stay true: each floor can be won, the rules hold, and a saved game goes on in the same way. At the end
//! are two helpers for whoever changes a floor, `watch` and `rates`.
#![cfg(test)]
use super::bot::Thought;
use super::hero::{self, Choice, RULES, Run};
use super::state::{Command, State};
use crate::kit::enemy::Level;
use crate::kit::fight;
use crate::kit::health::Health;
use crate::kit::menus::End;
use crate::kit::third_person::{self, ThirdPerson};
use agentengine_game::Rig;
use agentengine_game::prelude::*;

/// Nobody plays so long on one floor.
const LONG: u32 = 15 * 60 * 60;

/// How well somebody plays: he thinks again after so many ticks, and he knows what a shield and a dodge are for.
#[derive(Clone, Copy)]
struct Skill(u32, bool);
const GOOD: Skill = Skill(6, true);
const AVERAGE: Skill = Skill(14, true);
const BEGINNER: Skill = Skill(24, false);
const SKILLS: [(&str, Skill); 3] = [("beginner", BEGINNER), ("average", AVERAGE), ("good", GOOD)];

/// With another seed everybody has moved a little before he begins, and each fight goes another way.
fn begins(seed: u64, scene: &str, hero: &str, level: Level) -> Result<Play<State>> {
    let mut play = Play::<State>::scene(seed, scene)?;
    play.game_mut().choice = Choice { hero: hero.into(), level };
    play.step(1 + seed * 7);
    Ok(play)
}

/// Does what he thinks, as commands. What is pressed once goes only with a `fresh` thought.
fn act(game: &State, thought: &Thought, fresh: bool) -> Vec<Command> {
    let Some(at) = game.here() else { return Vec::new() };
    let level = |to: Vec3| Vec3::new(to.x - at.x, 0., to.z - at.z);
    let way = thought.way.iter().map(|to| level(*to)).find(|way| way.length() > 0.5);
    let way = way.map_or(Vec3::ZERO, Vec3::normalized);
    let has = |name: &str| thought.press.contains(&name);
    let shoots = has("strike") && hero::shoots(&game.world);
    let is_locked = game.world.find("hero").and_then(|hero| game.world.get::<ThirdPerson>(hero)?.foe).is_some();
    let mut all = Vec::new();
    if let Some(look) = thought.look.filter(|_| !is_locked) {
        let to = Vec3::FORWARD.signed_angle_to(level(look), Vec3::UP).to_degrees() as f32;
        let yaw = game.world.first::<Rig>().and_then(|(_, rig)| rig.yaw).unwrap_or(0.);
        let left = (to - yaw + 540.).rem_euclid(360.) - 180.;
        all.push(Command::Look(Gaze { yaw: (left * 0.2).clamp(-6., 6.), ..Gaze::default() }));
    }
    let (aim, dodge) = (has("block") || shoots, fresh && has("dodge"));
    all.push(Command::Walk(third_person::Wish { way, aim, dodge, ..Default::default() }));
    let mut press = |is: bool, command| all.extend(is.then_some(command));
    press(has("block"), Command::Fight(fight::Wish::Block));
    press(shoots, Command::Shoot);
    press(dodge, Command::Fight(fight::Wish::Dodge(way)));
    press(fresh && has("strike") && !shoots, Command::Fight(fight::Wish::Strike));
    press(fresh && has("heavy"), Command::Fight(fight::Wish::Heavy));
    press(fresh && has("lock"), Command::Lock);
    press(fresh && has("use"), Command::Use);
    press(fresh && has("drink"), Command::Drink);
    if game.rests {
        press(true, game.run.affords().map_or(Command::Rise, |name| Command::Buy(name.into())));
    }
    all
}

/// Play a floor to its end. It is a fault when he comes no further for half a minute.
fn plays(
    play: &mut Play<State>,
    skill: Skill,
    mut each: impl FnMut(&mut Play<State>, u32) -> Result<()>,
) -> Result<End> {
    let (mut thought, mut last) = (Thought::default(), (0, Vec3::ZERO));
    for tick in 0..LONG {
        let game = play.game();
        if let Some(outcome) = &game.menus.outcome {
            return Ok(outcome.end);
        }
        let here = game.here().unwrap_or_default();
        if (here - last.1).length() > 1. {
            last = (tick, here);
        }
        let stands = tick - last.0;
        if stands > 1800 {
            return Err(Fault::new(format!("he stands at {here:?}, and this is what he wants: {thought:?}")));
        }
        let fresh = tick % skill.0 == 0;
        if fresh && let Some(hero) = game.world.find("hero") {
            thought = game.think(hero);
            thought.press.retain(|name| skill.1 || !["block", "dodge"].contains(name));
        }
        // Where he is caught at a corner he steps aside, each time to another side.
        if stands > 90 && stands % 90 < 24 {
            let turn = Quat::from_axis_angle(Vec3::UP, f64::from(tick / 90) * 1.9);
            thought.way = vec![here + turn * Vec3::BACK * 4.];
        }
        for command in act(play.game(), &thought, fresh) {
            play.send(command);
        }
        play.step(1);
        each(play, tick)?;
    }
    let game = play.game();
    Err(Fault::new(format!("he walks around at {:?}, and this is what he wants: {thought:?}", game.here())))
}

fn is_won(scene: &str, hero: &str) {
    let mut play = begins(2, scene, hero, Level::Easy).unwrap();
    let end = plays(&mut play, GOOD, |_, _| Ok(())).unwrap();
    assert_eq!(end, End::Won, "{hero} in {scene}: {:?}", play.game().run);
    let [found, of] = play.game().found;
    assert_eq!(found, of, "{hero} in {scene} has found all chests");
}

#[test]
fn the_court_can_be_won() {
    is_won("courtyard", "mage");
}
#[test]
fn the_halls_can_be_won() {
    is_won("halls", "barbarian");
}
#[test]
fn the_crypt_can_be_won() {
    is_won("crypt", "knight");
}
#[test]
fn the_king_can_be_beaten() {
    is_won("throne", "knight");
}

#[test]
fn a_fire_sells_as_long_as_one_can_pay() {
    let first = &RULES.get().upgrades[0];
    let mut run = Run { gold: first.price + first.more, ..Run::default() };
    let before = run.gold;
    assert!(run.buy(&first.name) && run.gold == before - first.price);
    assert!(!run.buy(&first.name), "the second one costs more than he has left");
    run.gold = 10_000;
    while run.buy(&first.name) {}
    assert_eq!(run.bought[&first.name], first.most);
    assert!(!run.buy("no such thing"));
}

#[test]
fn who_is_struck_drinks_as_soon_as_he_can() -> Result<()> {
    let mut play = begins(3, "courtyard", "knight", Level::Normal)?;
    let hero = play.game().world.find("hero").expect("he is there");
    let flasks = play.game().run.flasks;
    // Nothing hurts him yet, and the display says so.
    play.send(Command::Drink).step(90);
    assert_eq!(play.game().run.flasks, flasks);
    play.game_mut().world.get_mut::<Health>(hero).expect("he can be hurt").lost = 60.;
    play.send(Command::Fight(fight::Wish::Heavy)).step(4);
    play.send(Command::Drink).step(2);
    assert_eq!(play.game().run.flasks, flasks, "both hands are at the sword");
    play.until(120, |game| game.run.flasks < flasks)?;
    play.step(60);
    assert!(play.game().world.get::<Health>(hero).is_some_and(|own| own.lost < 60.), "it has helped");
    Ok(())
}

#[test]
fn a_saved_game_goes_on_in_the_same_way() -> Result<()> {
    let mut play = begins(3, "halls", "knight", Level::Normal)?;
    let mut thought = Thought::default();
    for tick in 0..900 {
        if tick % 6 == 0
            && let Some(hero) = play.game().world.find("hero")
        {
            thought = play.game().think(hero);
        }
        for command in act(play.game(), &thought, tick % 6 == 0) {
            play.send(command);
        }
        play.step(1);
    }
    play.check()
}

/// Let the bot play one floor and take pictures of it:
/// `HERO=mage SCENE=crypt LEVEL=Hard SKILL=average SHOTS=.x/shots cargo test --release -- --ignored --nocapture watch`
#[test]
#[ignore = "to look at one floor"]
fn watch() -> Result<()> {
    let of = |name: &str, or: &str| std::env::var(name).unwrap_or(or.into());
    let level = [Level::Easy, Level::Hard].into_iter().find(|one| format!("{one:?}") == of("LEVEL", ""));
    let (scene, hero) = (of("SCENE", "courtyard"), of("HERO", "knight"));
    let (every, seed) = (of("EVERY", "360").parse().unwrap_or(360), of("SEED", "1").parse().unwrap_or(1));
    let mut play = begins(seed, &scene, &hero, level.unwrap_or_default())?;
    let skill = SKILLS.into_iter().find(|(name, _)| *name == of("SKILL", "good")).map_or(GOOD, |(_, skill)| skill);
    let mut time = 0;
    let end = plays(&mut play, skill, |play, tick| {
        time = tick / 60;
        let Ok(folder) = std::env::var("SHOTS") else { return Ok(()) };
        std::fs::create_dir_all(&folder).unwrap();
        if tick % every == 0 { play.shot(format!("{folder}/{scene}-{tick:05}.png")).map(drop) } else { Ok(()) }
    })?;
    let game = play.game();
    println!("{hero} in {scene}: {end:?} in {time} s, chests {:?}, {} foes, {:?}", game.found, game.beaten, game.run);
    Ok(())
}

/// How often a beginner, an average and a good player win, in per cent: each hero on each floor, four times.
/// `cargo test --release -- --ignored --nocapture rates`
#[test]
#[ignore = "takes ten minutes"]
fn rates() {
    let rate = |skill, scene: &str, hero: &str, level| {
        let games: Vec<_> = (0..4)
            .map(|seed| {
                let mut ticks = 0;
                let mut play = begins(seed, scene, hero, level).unwrap();
                let end = plays(&mut play, skill, |_, tick| {
                    ticks = tick;
                    Ok(())
                });
                let here = play.game().here().unwrap_or_default();
                match &end {
                    Ok(End::Won) => {}
                    Ok(_) => println!("{hero} in {scene}, {level:?}, seed {seed}: falls at {here:?}"),
                    Err(fault) => println!("{hero} in {scene}, {level:?}, seed {seed}: {fault}"),
                }
                (end.is_ok_and(|end| end == End::Won), ticks / 60)
            })
            .collect();
        let won = games.iter().filter(|(won, _)| *won).count() * 100 / games.len();
        format!("{scene} {won:3} % {:4} s", games.iter().map(|(_, time)| time).sum::<u32>() / games.len() as u32)
    };
    // Only what is asked for, such as `SCENE=throne LEVEL=Hard SKILL=beginner`.
    let asked = |what: &str, name: String| std::env::var(what).map_or(true, |only| only == name);
    let floors = ["courtyard", "halls", "crypt", "throne"].into_iter().filter(|name| asked("SCENE", name.to_string()));
    let floors: &Vec<_> = &floors.collect();
    for level in [Level::Easy, Level::Normal, Level::Hard].into_iter().filter(|one| asked("LEVEL", format!("{one:?}")))
    {
        std::thread::scope(|scope| {
            for hero in ["knight", "barbarian", "mage"] {
                scope.spawn(move || {
                    for (name, skill) in SKILLS.into_iter().filter(|(name, _)| asked("SKILL", name.to_string())) {
                        let all = floors.iter().map(|scene| rate(skill, scene, hero, level));
                        println!("RATE {level:?} {name} {hero}: {}", all.collect::<Vec<_>>().join(", "));
                    }
                });
            }
        });
    }
}
