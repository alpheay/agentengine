//! What has to be true, and a tool that looks for new levels. `cargo test levels -- --nocapture` tells how hard each
//! one is, and `LEVEL=kitchen-6 cargo test --release dig -- --ignored --nocapture` makes a harder one of it.
#![cfg(test)]
use super::level::{self, Level};
use super::rules::{Now, Plan, Way, Who};
use super::solve::{Answer, solve};
use super::state::{Command, State};
use crate::kit::menus::Page;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use std::collections::HashMap;
use std::fmt::Write;

fn all() -> Vec<(String, Level)> {
    level::all(&Play::<State>::new(1).unwrap().game().world)
}
/// `URDL` as steps, and back.
fn ways(text: &str) -> Vec<Way> {
    text.chars().map(|letter| Way::ALL["URDL".find(letter).unwrap()]).collect()
}
fn text(ways: &[Way]) -> String {
    ways.iter().map(|way| ["U", "R", "D", "L"][*way as usize]).collect()
}

/// How hard a level is.
struct Rate {
    way: Vec<Way>,
    /// Pushes, and how often another thing or another direction comes next.
    pushes: usize,
    turns: usize,
    /// Of all that can be reached, the part from which there is no way to the end any more, in percent.
    lost: usize,
}

fn rate(plan: &Plan, first: &Now, most: usize) -> Option<Rate> {
    let (Answer::Way(way), _) = solve(plan, first) else { return None };
    let (mut now, mut pushes) = (first.clone(), Vec::new());
    for one in &way {
        let mut seen = Vec::new();
        now.go(plan, *one, &mut seen);
        let pushed = seen.iter().filter(|moved| moved.beat == 0 && matches!(moved.who, Who::Thing(_)));
        pushes.extend(pushed.map(|moved| (moved.who, *one)));
    }
    // Everything that can happen, and from where it can.
    let mut known = HashMap::from([((first.key(plan), first.power, false), 0)]);
    let (mut all, mut from, mut next) = (vec![first.clone()], vec![vec![]], 0);
    while next < all.len() && all.len() < most {
        for one in Way::ALL {
            let mut then = all[next].clone();
            if then.go(plan, one, &mut Vec::new()) {
                let at = *known.entry((then.key(plan), then.power, then.awake)).or_insert(all.len());
                if at == all.len() {
                    all.push(then);
                    from.push(vec![]);
                }
                from[at].push(next);
            }
        }
        next += 1;
    }
    let mut good: Vec<bool> = all.iter().map(|now| now.is_won(plan)).collect();
    let mut open: Vec<usize> = (0..all.len()).filter(|at| good[*at]).collect();
    while let Some(at) = open.pop() {
        open.extend(from[at].iter().filter(|before| !std::mem::replace(&mut good[**before], true)));
    }
    let lost = good.iter().filter(|good| !**good).count() * 100 / good.len();
    let turns = pushes.chunk_by(|a, b| a == b).count();
    Some(Rate { way, pushes: pushes.len(), turns, lost })
}

/// Every level has a way to its end, and says how long the shortest one is.
#[test]
fn levels() {
    let (mut wrong, mut before) = (String::new(), (String::new(), 0));
    println!("{:12} {:>5} {:>6} {:>5} {:>5}  way", "", "steps", "pushes", "turns", "lost");
    for (name, level) in all() {
        let (plan, now) = level.plan(0).unwrap();
        let Some(rate) = rate(&plan, &now, 60_000) else {
            let _ = writeln!(wrong, "assets/levels/{name}.toml: nobody can solve it");
            continue;
        };
        let best = rate.way.len() as u32;
        println!("{name:12} {best:5} {:6} {:5} {:4}%  {}", rate.pushes, rate.turns, rate.lost, text(&rate.way));
        if level.best != best {
            let _ = writeln!(wrong, "assets/levels/{name}.toml: write `best = {best}`");
        }
        let room = level.room_of(&name).to_owned();
        if before.0 == room && best < before.1 {
            let _ = writeln!(
                wrong,
                "assets/levels/{name}.toml: it is easier than the one before, so give it another number"
            );
        }
        before = (room, best);
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

/// What a map looks like after some steps.
fn after(rows: &str, below: &str, power: u8, steps: &str) -> String {
    let (plan, mut now) = Plan::read(rows, below, power).unwrap();
    for way in ways(steps) {
        now.go(&plan, way, &mut Vec::new());
    }
    let mut map: Vec<Vec<char>> =
        rows.lines().map(|row| row.chars().map(|one| if one == '#' { '#' } else { '.' }).collect()).collect();
    let mut put = |at: u8, letter: char| map[usize::from(at / plan.wide)][usize::from(at % plan.wide)] = letter;
    now.rugs.iter().for_each(|at| put(*at, '='));
    now.things.iter().zip(&plan.kinds).for_each(|(at, kind)| put(*at, *kind));
    now.robots.iter().zip(['@', '&']).for_each(|(at, robot)| put(*at, robot));
    let map: Vec<String> = map[1..map.len() - 1].iter().map(|row| row[1..row.len() - 1].iter().collect()).collect();
    format!(
        "{}{}",
        map.join("/"),
        if now.is_lost(&plan) {
            " lost"
        } else if now.is_won(&plan) {
            " won"
        } else {
            ""
        }
    )
}

#[test]
fn rules() {
    // One thing can be pushed, and two not.
    assert_eq!(after("######\n#@cC.#\n######", "", 0, "R"), ".@c. won");
    assert_eq!(after("######\n#@cc.#\n#C...#\n######", "", 0, "RR"), "@cc./....");
    // Ice: things glide, robots too, and it ends where the ice ends.
    assert_eq!(after("########\n#@c~~.C#\n########", "", 0, "R"), ".@..c.");
    assert_eq!(after("########\n#@~~c.C#\n########", "", 0, "R"), "..@c..", "what lies there is not pushed by gliding");
    // A rug takes along whoever comes onto it, up to the wall.
    assert_eq!(after("########\n#@=...c#\n#C.....#\n########", "", 0, "R"), "....@c/......");
    assert_eq!(after("########\n#@c=...#\n#C.....#\n########", "", 0, "R"), ".@...c/......");
    // A door is open while something stands on the button.
    let door = "########\n#@c(.)C#\n#......#\n########";
    assert_eq!(after(door, "", 0, "RDRRRU"), "..c.@./......");
    assert_eq!(after(door, "", 0, "DRRRRU"), ".c..../....@.");
    assert_eq!(after("######\n#c@)C#\n######", "\n (", 0, "R"), "c.@.", "a button below a thing");
    // The twin goes the other way, and up is up for both.
    assert_eq!(after("########\n#@....&#\n#......#\n#c...C.#\n########", "", 0, "RD"), "....../.@..&./c.....");
    // Beside the dog no thing may come down, but robots may.
    let dog = "######\n#z..C#\n#....#\n#.@c.#\n######";
    assert_eq!(after(dog, "", 0, "ULLR"), "..../.@../..c.");
    assert_eq!(after("######\n#z.cC#\n#..@.#\n######", "", 0, "RUL"), ".c@./.... lost");
    // The battery ends, unless one comes to the socket in time.
    assert_eq!(after("########\n#@....c#\n#C.....#\n########", "", 3, "RRRR"), "...@.c/...... lost");
    let last = "########\n#@.cC..#\n#......#\n########";
    assert_eq!(after(last, "", 2, "RRR"), "..@c../...... won", "the last step ends it, and nothing moves any more");
    assert_eq!(after("########\n#@.+..c#\n#C.....#\n########", "", 3, "RRRR"), "....@c/......");
}

#[test]
fn mistakes_have_a_line_and_a_way_out() {
    let mistake = |rows: &str| Plan::read(rows, "", 0).unwrap_err().to_string();
    assert!(mistake("#####\n#@c?#\n#####").contains("rows:2: nobody knows `?`"));
    assert!(mistake("#####\n#@cC\n#####").contains("rows:2: a room is a rectangle"));
    assert!(mistake("#####\n#@.C#\n#####").contains("1 places `C` and only 0 things `c`"));
    assert!(mistake("#####\n#.cC#\n#####").contains("0 robots"));
    let play = Play::<State>::new(1).unwrap();
    assert!(play.mistakes().is_empty(), "{:?}", play.mistakes());
}

/// From the title through all levels to the last page, each with the fewest steps.
#[test]
fn from_the_title_to_the_end() -> Result<()> {
    let levels = all();
    let mut play = Play::<State>::new(1)?;
    play.step(200);
    assert!(play.game().steps > 0, "the robot works behind the title");
    play.click("title/entries/play")?;
    for (i, (name, level)) in levels.iter().enumerate() {
        play.until(300, |game| game.level == *name && !game.menus.is_paused())?;
        let (plan, now) = level.plan(0)?;
        let Answer::Way(way) = solve(&plan, &now).0 else { panic!("{name}") };
        for way in way {
            play.send(Command::Go(way)).step(1);
        }
        play.until(1500, |game| game.menus.page == Page::End)?;
        assert_eq!((play.game().steps, play.game().stars()), (level.best, 3), "{name}");
        // No page keeps anybody waiting: the first click goes on.
        play.step(5);
        if i + 1 < levels.len() {
            play.click("end/buttons/next")?;
        }
    }
    assert!(play.ui()?.contains("The house is tidy"));
    play.click("end/buttons/levels")?.step(20);
    assert_eq!(play.game().menus.page, Page::Levels);
    assert!(play.log().iter().all(|line| !line.starts_with("error") && !line.starts_with("warn")), "{:?}", play.log());
    play.check()
}

/// Keys, a hint, steps back, a new beginning, and the battery of the gentle game.
#[test]
fn a_player_can_go_back() -> Result<()> {
    let mut play = Play::<State>::scene(1, "living-2")?;
    play.step(30);
    let first = play.game().now.clone();
    for key in ["d", "d", "s"] {
        play.press(key).step(20);
    }
    assert_eq!(play.game().steps, 3);
    let third = play.game().now.clone();
    play.press("h").step(1);
    assert!(!play.game().hint.is_empty(), "there is a hint");
    play.press("z").step(20);
    assert_eq!((play.game().steps, play.game().hint.len()), (2, 0));
    play.press("d").step(20).press("r").step(20);
    assert_eq!((play.game().steps, &play.game().now), (0, &first));
    play.press("z").step(3).press("z").step(3);
    assert_eq!(play.game().steps, 2, "a new beginning can be taken back too");
    play.press("s").step(20);
    assert_eq!(play.game().now, third);
    play.hold("z").step(90);
    assert_eq!((play.game().steps, &play.game().now), (0, &first), "held, it goes back to the start");
    play.check()
}

/// Whoever is stuck chooses another level in the pause, and whoever is in a hurry goes on without the dance.
#[test]
fn nobody_is_kept_waiting() -> Result<()> {
    let mut play = Play::<State>::scene(1, "living-1")?;
    play.step(30).press("escape").step(20).click("pause/entries/levels")?.step(20);
    assert_eq!(play.game().menus.page, Page::Levels);
    play.press("escape").step(10).press("escape").step(10);
    assert_eq!(play.game().menus.page, Page::Game);
    for _ in 0..3 {
        play.press("d").step(14);
    }
    assert!(play.game().now.is_won(&play.game().plan) && play.game().menus.page == Page::Game);
    play.press("enter").step(3);
    assert_eq!(play.game().menus.page, Page::End);
    play.press("enter").step(1).until(120, |game| game.level == "living-2" && !game.menus.is_paused())?;
    play.check()
}

#[test]
fn a_gentle_battery_holds_more() -> Result<()> {
    let mut play = Play::<State>::scene(1, "attic-1")?;
    assert_eq!(play.game().plan.full, 12);
    play.send(Command::Ease(0)).send(Command::Menu(crate::kit::menus::Command::Again)).step(200);
    assert_eq!(play.game().plan.full, 18);
    Ok(())
}

/// Looks for a harder level with the same things as in a first draft, in about a minute. It moves all but walls, doors,
/// the dog and wide furniture, and keeps what needs more pushes. The draft only has to have a way to its end.
#[test]
#[ignore = "a tool: LEVEL=kitchen-6 cargo test --release dig -- --ignored --nocapture"]
fn dig() {
    let name = std::env::var("LEVEL").expect("LEVEL=<name of a file in assets/levels>");
    // Hard is not always good: with MOST=24 it stays below so many steps.
    let most = std::env::var("MOST").ok().and_then(|most| most.parse().ok()).unwrap_or(60);
    let draft = level::level(&Play::<State>::new(1).unwrap().game().world, &name).unwrap();
    let value = |level: &Level| {
        let (plan, now) = level.plan(0).ok().filter(|(plan, now)| now.at_home(plan) == 0)?;
        let rate = rate(&plan, &now, 20_000).filter(|rate| rate.way.len() < most)?;
        Some((rate.turns as f64 * 2. + rate.pushes as f64 * 0.3 + rate.lost as f64 * 0.03, rate))
    };
    let mut best: Vec<(f64, String)> = Vec::new();
    for seed in 0..8 {
        let (mut dice, mut now) = (Random::new(seed), draft.clone());
        let mut points = value(&now).expect("the draft has a way to its end").0;
        let mut text = String::new();
        for round in 0..800 {
            let mut next = now.clone();
            (0..dice.range(1., 4.) as u32).for_each(|_| swap(&mut next, &mut dice));
            let heat = 2. * (1. - f64::from(round) / 800.) + 0.02;
            let Some((new, rate)) = value(&next) else { continue };
            if new >= points || dice.chance(real::exp((new - points) / heat)) {
                (points, now) = (new, next);
                let below = if now.below.trim().is_empty() {
                    String::new()
                } else {
                    format!("\nbelow = \"\"\"\n{}\"\"\"", now.below)
                };
                let lines = format!("rows = \"\"\"\n{}\"\"\"{below}", now.rows);
                text = format!(
                    "# {} steps, {} pushes, {} turns, {} % lost\n{lines}",
                    rate.way.len(),
                    rate.pushes,
                    rate.turns,
                    rate.lost
                );
            }
        }
        best.push((points, text));
    }
    best.sort_by(|a, b| b.0.total_cmp(&a.0));
    best.iter().take(4).for_each(|(_, text)| println!("{text}\n"));
}
/// Two cells change places, with what lies below them.
fn swap(level: &mut Level, dice: &mut Random) {
    let (wide, high) = (level.rows.lines().next().map_or(0, str::len), level.rows.lines().count());
    let mut maps = [&level.rows, &level.below].map(|map| {
        let row = |y: usize| format!("{:wide$}", map.lines().nth(y).unwrap_or_default()).into_bytes();
        (0..high).map(row).collect::<Vec<_>>()
    });
    let mut cell = || (dice.range(1., high as f64 - 1.) as usize, dice.range(1., wide as f64 - 1.) as usize);
    let ((y, x), (v, u)) = (cell(), cell());
    let is_fixed = |y: usize, x: usize| {
        let (rows, own) = (&maps[0], maps[0][y][x]);
        let is_wide = [rows[y][x - 1], rows[y][x + 1], rows[y - 1][x], rows[y + 1][x]].contains(&own);
        b"#)]}z".contains(&own) || own.is_ascii_digit() && is_wide
    };
    if is_fixed(y, x) || is_fixed(v, u) {
        return;
    }
    for map in &mut maps {
        (map[y][x], map[v][u]) = (map[v][u], map[y][x]);
    }
    let text =
        |map: &[Vec<u8>]| map.iter().map(|row| String::from_utf8_lossy(row).trim_end().to_owned() + "\n").collect();
    (level.rows, level.below) = (text(&maps[0]), text(&maps[1]));
}
