//! What must stay true, also after a change of the files. `cargo test balance -- --nocapture` prints how hard every battle is.
#![cfg(test)]
use super::files::{self, Field, Kind, LEVELS};
use super::rules::{Aim, Battle, Event, Goal, Side};
use super::state::{Act, Command, Page, State};
use super::{mind, show, why};
use crate::kit::{menus, saves};
use agentengine_game::prelude::*;

/// The battles of `assets/battles` that are played here. One can be both.
const FIRST: &str = "ford";
const LONG: &str = "keep";

/// A small board. The team stands at `1`, `2` .. of `things`.
fn board(play: &Play<State>, team: &str, [ground, heights, things]: [&str; 3]) -> Battle {
    let kinds = files::kinds(&play.game().world);
    let team: Vec<(String, Kind)> = team.split(' ').map(|name| (name.into(), kinds[name].clone())).collect();
    let field =
        Field { ground: ground.into(), heights: heights.into(), things: things.into(), rounds: 5, ..Field::default() };
    Battle::new(&field, &team, &kinds, &LEVELS.levels[1]).unwrap()
}
const FLAT: &str = "000000";

#[test]
fn the_rules_hold() -> Result<()> {
    let play = Play::<State>::new(1)?;
    // Whoever is pushed into water is gone, and nothing else is hurt.
    let mut one = board(&play, "knight", ["....~.", FLAT, "..1b.b"]);
    one.strike(0, [3, 0]);
    assert_eq!((one.pieces[1].is_here(), one.pieces[2].health, one.won), (false, 2, None));
    // Two who bump into each other lose 1 each, beside what the blow takes.
    let mut one = board(&play, "knight", ["......", FLAT, ".1bb.b"]);
    one.strike(0, [2, 0]);
    assert_eq!((one.pieces[1].health, one.pieces[2].health), (0, 1));
    // On ice somebody slides on, and a plan goes along with whoever is pushed.
    let mut one = board(&play, "knight", ["..===.", FLAT, "1b...."]);
    one.pieces[1].plan = Some([-1, 0]);
    one.strike(0, [1, 0]);
    assert_eq!((one.pieces[1].cell, one.pieces[1].plan), ([5, 0], Some([-1, 0])));
    one.end_round();
    assert_eq!(one.pieces[0].health, 4, "it has struck an empty cell");
    // A shield keeps off what comes from the front, and not what comes from behind. The rogue slips past it.
    let mut one = board(&play, "rogue ranger", ["......", FLAT, "2..g1."]);
    one.pieces[2].looks = [-1, 0];
    one.strike(1, [3, 0]);
    assert_eq!(one.pieces[2].health, 3);
    one.strike(0, [3, 0]);
    assert_eq!(one.pieces[2].health, 0);
    // From above a blow takes 1 more, a step of two is too high to climb, and a fall hurts.
    let mut one = board(&play, "ranger knight", ["......", "211000", "21..b."]);
    assert_eq!(one.reasons(0, 2, [1, 0])[0], (1, "from above"));
    one.strike(0, [4, 0]);
    assert_eq!(one.pieces[2].health, 0);
    let mut one = board(&play, "knight", ["......", "022100", ".1b..."]);
    assert!(!one.walks(0).contains(&[0, 0]));
    one.strike(0, [2, 0]);
    assert_eq!((one.pieces[1].cell, one.pieces[1].health), ([3, 0], 0));
    // Powder bursts, and that sets off the powder beside it.
    let mut one = board(&play, "ranger", ["......", FLAT, "1..oob"]);
    one.strike(0, [3, 0]);
    assert_eq!((one.won, one.pieces.iter().filter(|piece| piece.is_here()).count()), (Some(true), 1));
    // Fire goes over to tall grass, hurts whoever stands in it, and eats a bridge.
    let mut one = board(&play, "mage", [".../b/".replace('b', "/").as_str(), FLAT, "1....b"]);
    one.strike(0, [3, 0]);
    one.end_round();
    one.end_round();
    assert_eq!((one.pieces[1].health, one.spot([4, 0]).fire > 0), (2, true));
    one.end_round();
    assert_eq!(one.pieces[1].health, 1);
    let mut one = board(&play, "mage", ["..___.", FLAT, "1..b.b"]);
    one.pieces[1].health = 9;
    one.strike(0, [3, 0]);
    (0..2).for_each(|_| one.end_round());
    assert!(!one.pieces[1].is_here(), "the planks below it have burnt");
    // Without any lantern the battle is lost.
    let mut one = board(&play, "knight ranger", ["......", FLAT, "12lb.."]);
    one.pieces[2].plan = Some([-1, 0]);
    one.end_round();
    assert_eq!(one.won, Some(false));
    // Whoever cannot strike yet comes nearer, down from a hill too, and an archer into a line with somebody.
    for (letter, steps) in [("b", 3), ("a", 2)] {
        let things = format!(".....{letter}\n......\n1.....");
        let mut one = board(&play, "knight", ["......\n......\n......", "000012\n000012\n000001", &things]);
        let mut random = Random::new(1);
        for _ in 0..steps {
            (one.pieces[1].plan, one.pieces[1].walked) = (None, false);
            mind::think(&mut one, 1, 1., &mut random);
        }
        assert!(one.pieces[1].plan.is_some(), "{letter} waits at {:?}", one.pieces[1].cell);
    }
    // The king gets up again once, and what he was about to do is off.
    let mut one = board(&play, "knight", ["......", FLAT, "k.1..."]);
    one.goal = Goal::Fell("king".into());
    (one.pieces[1].health, one.pieces[1].cell, one.pieces[1].plan) = (1, [3, 0], Some([-1, 0]));
    one.pieces[0].strike.harm = 9;
    one.strike(0, [3, 0]);
    assert_eq!((one.pieces[1].health, one.pieces[1].plan, one.won), (4, None, None));
    one.strike(0, [3, 0]);
    assert_eq!(one.won, Some(true));
    Ok(())
}

/// So often of `games` a player wins who takes one of the best `few` things at a time: 1 is good, 12 is a beginner.
fn wins(name: &str, level: usize, few: usize, games: u64, world: &World) -> Result<(u64, f64, f64)> {
    let (kinds, level) = (files::kinds(world), &LEVELS.levels[level]);
    let field = &world.files::<Field>()[name];
    let (mut won, mut rounds, mut lanterns) = (0, 0., 0.);
    for seed in 0..games {
        let mut random = Random::new(seed);
        let team = files::company(world, &field.team);
        let team = super::road::with_gifts(world, name, team, &mut random)?; // ROAD
        let end = mind::play_out(Battle::new(field, &team, &kinds, level)?, level.clever, few, &mut random);
        assert!(end.round <= field.rounds, "{} never ends", field.name);
        won += u64::from(end.won == Some(true));
        (rounds, lanterns) = (rounds + f64::from(end.round), lanterns + end.lanterns() as f64);
    }
    Ok((won, rounds / games as f64, lanterns / games as f64))
}

#[test]
fn balance() -> Result<()> {
    let play = Play::<State>::new(1)?;
    let world = &play.game().world;
    // `GAMES=100 cargo test balance -- --nocapture` is a better measure.
    let games = std::env::var("GAMES").ok().and_then(|games| games.parse().ok()).unwrap_or(8);
    println!("won by a beginner / a middling / a good player, the rounds and the lanterns that a good one keeps");
    for name in world.files::<Field>().keys() {
        let mut line = format!("{name:8}");
        for (n, level) in LEVELS.levels.iter().enumerate() {
            let [weak, middle, (good, rounds, lanterns)] =
                [wins(name, n, 12, games, world)?, wins(name, n, 4, games, world)?, wins(name, n, 1, games, world)?];
            let share = |won: u64| 100 * won / games;
            line += &format!(
                "  {} {:3} /{:3} /{:3} %, {rounds:.1}, {lanterns:.1}",
                level.name,
                share(weak.0),
                share(middle.0),
                share(good)
            );
            assert!(n > 0 || good * 4 >= games * 3, "{name} is too hard for the first level: {line}");
            let must = n < 2;
            let must = must || n > 1; // ROAD
            assert!(good > 0 || !must, "nobody can win {name}: {line}");
        }
        println!("{line}");
    }
    Ok(())
}

/// Plays what waits now: the next thing of a battle as a good player would do it.
pub fn play_on(play: &mut Play<State>, few: usize) -> Result<()> {
    play.until(2400, |game| !game.show.is_busy())?;
    let game = play.game();
    match game.page {
        Page::Title => {}
        Page::Road | Page::Gifts => super::road::tests::go_on(play)?, // ROAD
        Page::Battle => {
            // What has been shown is what is.
            for (n, (seen, real)) in game.show.seen.pieces.iter().zip(&game.battle.pieces).enumerate() {
                let same =
                    (seen.cell, seen.looks, seen.health, seen.plan) == (real.cell, real.looks, real.health, real.plan);
                assert!(same || !real.is_here() && !seen.is_here(), "{n} in {}: {seen:?} {real:?}", game.field.name);
            }
            let Some(next) = mind::advise(&game.battle, few, &mut Random::new(play.tick().0)) else {
                play.send(Command::End).step(1).send(Command::End).step(2);
                return Ok(());
            };
            let to = next.walk.or(next.strike).unwrap();
            play.send(Command::Hero(next.who)).step(1).send(Command::Point(to)).step(1);
            if next.walk.is_none() && play.game().sight.act != Act::Strike(to) {
                play.send(Command::Aim).step(1);
            }
            play.send(Command::Click).step(2);
        }
    }
    Ok(())
}

/// Whoever only passes is under attack after two rounds, and has lost or is badly hurt at the end. None of them waits on
/// its hill: whoever cannot strike comes nearer.
#[test]
fn whoever_waits_is_attacked() -> Result<()> {
    const GAMES: u64 = 10;
    let play = Play::<State>::new(1)?;
    let world = &play.game().world;
    let (kinds, level) = (files::kinds(world), &LEVELS.levels[1]);
    let mut lazy = Vec::new();
    for (name, field) in world.files::<Field>().iter() {
        let (mut early, mut heroes, mut late, mut idle, mut turns) = (0, 0, 0, 0, 0);
        for seed in 0..GAMES {
            let mut random = Random::new(seed);
            let mut battle = Battle::new(field, &files::company(world, &field.team), &kinds, level)?;
            let health = |battle: &Battle| battle.side(Side::Us).map(|(_, piece)| piece.health).sum::<i32>();
            let all = [health(&battle), battle.lanterns() as i32];
            let [mut hurt, mut hero] = [false; 2];
            while battle.won.is_none() {
                let before: Vec<_> = battle.side(Side::Them).map(|(who, piece)| (who, piece.cell)).collect();
                mind::think_all(&mut battle, level.clever, &mut random);
                turns += before.len();
                let stays =
                    |(who, cell): &&(usize, _)| battle.pieces[*who].cell == *cell && battle.pieces[*who].plan.is_none();
                idle += before.iter().filter(stays).count();
                battle.end_round();
                let told = std::mem::take(&mut battle.told);
                if battle.round <= 3 {
                    let ours = |event: &Event| matches!(event, Event::Hurt { who, .. } if battle.pieces[*who].side != Side::Them);
                    hurt |= told.iter().any(ours);
                    hero |= health(&battle) < all[0];
                }
            }
            early += u64::from(hurt);
            heroes += u64::from(hero);
            late += u64::from(battle.won == Some(false) || health(&battle) * 2 <= all[0]);
        }
        println!(
            "{name:8} of {GAMES}: attacked in two rounds {early}, a hero {heroes}, lost or badly hurt {late}, {idle} of {turns} turns idle"
        );
        if early < GAMES || late < GAMES || idle * 12 > turns {
            lazy.push(name.clone());
        }
    }
    assert!(lazy.is_empty(), "the dead only wait in {lazy:?}");
    Ok(())
}

/// From the title to the result, with what a player would press.
#[test]
fn a_battle_from_the_title_to_its_end() -> Result<()> {
    let mut play = Play::<State>::new(3)?;
    let name = play.game().world.files::<Field>()[FIRST].name.clone();
    play.game_mut().menus.levels = vec![menus::Level { name: name.clone(), ..menus::Level::default() }];
    play.step(30).send(Command::Menu(menus::Command::Play(name))).step(150);
    play.send(Command::Level(0)).send(Command::Fast(true)).step(2);
    for _ in 0..200 {
        if play.game().battle.won.is_none() {
            play_on(&mut play, 1)?;
        }
    }
    play.until(900, |game| game.menus.page == menus::Page::End)?;
    assert_eq!(play.game().battle.won, Some(true));
    assert!(play.mistakes().is_empty(), "{:?}", play.mistakes());
    play.check()
}

#[test]
fn a_saved_battle_goes_on_the_same() -> Result<()> {
    let save = |command| Command::Menu(menus::Command::Saves(command));
    let mut play = Play::<State>::scene(1, LONG)?;
    (0..6).try_for_each(|_| play_on(&mut play, 1))?;
    play.until(900, |game| !game.show.is_busy())?;
    play.send(save(saves::Command::Save("1".into()))).step(60);
    let mut ends = Vec::new();
    for _ in 0..2 {
        (0..12).try_for_each(|_| play_on(&mut play, 1))?;
        play.until(900, |game| !game.show.is_busy())?;
        ends.push(play.game().battle.clone());
        play.send(save(saves::Command::Load("1".into()))).step(200);
    }
    assert!(ends[0] == ends[1] && ends[0] != play.game().battle);
    Ok(())
}

#[test]
fn a_walk_and_a_round_can_be_taken_back() -> Result<()> {
    let mut play = Play::<State>::scene(1, FIRST)?;
    play.until(900, |game| !game.show.is_busy())?;
    let begun = play.game().battle.clone();
    let cell = begun.walks(0)[0];
    play.send(Command::Hero(0)).step(1).send(Command::Point(cell)).step(1).send(Command::Click).step(200);
    assert_eq!(play.game().battle.pieces[0].cell, cell);
    play.send(Command::Undo).step(2);
    assert!(play.game().battle == begun);
    // After a strike only the whole round can.
    while !play.game().battle.pieces.iter().any(|piece| piece.side == Side::Us && piece.struck) {
        play_on(&mut play, 1)?;
    }
    play.until(900, |game| !game.show.is_busy())?;
    play.send(Command::Undo).step(2);
    assert!(play.game().battle == begun && play.game().rewinds == 0);
    play.send(Command::Undo).step(2);
    assert!(play.game().battle == begun);
    Ok(())
}

/// One of them thinks in each tick, and what comes of it is what they would have done all at once.
#[test]
fn the_dead_think_one_after_the_other() -> Result<()> {
    let mut play = Play::<State>::scene(1, LONG)?;
    play.until(900, |game| !game.show.is_busy())?;
    play.send(Command::End).step(1);
    let (mut battle, mut random) = (play.game().battle.clone(), play.game().random.clone());
    battle.end_round();
    let count = battle.side(Side::Them).count() as u64;
    mind::think_all(&mut battle, play.game().level().clever, &mut random);
    let ticks = play.send(Command::End).until(90, |game| game.battle.round == 2 && game.show.thinks.is_none())?;
    assert!(ticks > count, "{count} of them have thought in {ticks} ticks");
    assert!(play.game().battle.pieces == battle.pieces);
    Ok(())
}

/// Whoever is pushed over two cells, and whoever walks while Shift goes down, moves evenly and does not leap.
#[test]
fn nobody_leaps() -> Result<()> {
    let mut play = Play::<State>::scene(1, FIRST)?;
    play.until(900, |game| !game.show.is_busy())?;
    let who = play.game().battle.side(Side::Them).next().expect("somebody of them").0;
    let [x, y] = play.game().battle.pieces[who].cell;
    let queue = &mut play.game_mut().show.queue;
    queue.push(Event::Pushed { who, to: [x + 1, y] }, 0.18);
    queue.push(Event::Pushed { who, to: [x + 2, y] }, 0.18);
    queue.push(Event::Walked { who, path: vec![[x + 1, y], [x, y]] }, 0.72);
    let mut last = None;
    for tick in 0..90 {
        play.send(Command::Fast(tick > 34)).step(1);
        let world = &play.game().world;
        let at = world.global(world.find(&format!("p{who}")).expect("its figure")).origin;
        let far = last.map_or(0., |last: Vec3| Vec3::new(at.x, last.y, at.z).distance_to(last));
        assert!(far < 0.45, "{far} m in tick {tick}");
        last = Some(at);
    }
    Ok(())
}

/// The board moves below a mouse that lies still. That must not take the cursor from whoever plays with keys.
#[test]
fn keys_keep_the_cursor() -> Result<()> {
    let mut play = Play::<State>::scene(1, FIRST)?;
    play.until(900, |game| !game.show.is_busy())?;
    play.point(640., 360.).step(2);
    let pointed = play.game().choice.cursor;
    assert_eq!(play.game().choice.pointed, Some(pointed));
    play.press("w").step(2);
    let cursor = play.game().choice.cursor;
    assert_ne!(cursor, pointed);
    play.send(Command::Turn(1)).step(90);
    assert_eq!((play.game().choice.cursor, play.game().choice.keys), (cursor, true));
    // Also farther than half round it comes to rest.
    play.send(Command::Turn(1)).send(Command::Turn(1)).step(200);
    let eye = |play: &Play<State>| {
        play.game().world.all::<Camera>().map(|(one, _)| play.game().world.global(one).origin).next()
    };
    let before = eye(&play).expect("a camera");
    assert!(eye(play.step(20)).expect("a camera").distance_to(before) < 0.01);
    play.point(800., 460.).step(2);
    assert_eq!((Some(play.game().choice.cursor), play.game().choice.keys), (play.game().choice.pointed, false));
    Ok(())
}

/// What is said before a blow tells what the blow takes and why.
#[test]
fn a_preview_says_why() -> Result<()> {
    let mut play = Play::<State>::scene(1, FIRST)?;
    play.until(900, |game| !game.show.is_busy())?;
    // The knight stands beside one of them and a step higher, and behind that one is water.
    let mut one = board(&play, "knight", ["......", "100000", "1b...."]);
    one.spots[2].ground = super::rules::Ground::Water;
    one.pieces[1].health = 5;
    play.game_mut().battle = one.clone();
    play.send(Command::Hero(0)).step(1).send(Command::Point([1, 0])).step(1);
    let sight = &play.game().sight;
    assert_eq!((&sight.act, &sight.falls), (&Act::Strike([1, 0]), &vec![(1, [2, 0])]));
    assert!(sight.says.ends_with("falls into the water"), "{}", sight.says);
    // Now a lantern is on that cell.
    let mut one = board(&play, "knight", ["......", "100000", "1bl..."]);
    one.pieces[1].health = 5;
    play.game_mut().battle = one;
    play.step(1);
    let sight = &play.game().sight;
    let said = "loses 3 (+1 from above, +1 by the push), Lantern loses 1 (by the push)";
    assert!(sight.says.ends_with(said), "{}", sight.says);
    // Out of reach it says why.
    play.send(Command::Point([1, 0])).step(1);
    play.game_mut().battle.pieces[1].cell = [5, 0];
    play.send(Command::Point([5, 0])).step(1);
    let sight = &play.game().sight;
    assert!(sight.act == Act::Nothing && sight.says.contains("too far away"), "{:?} {}", sight.act, sight.says);
    Ok(())
}

/// Each reason for which a click does nothing has its own words.
#[test]
fn a_cell_says_why_not() -> Result<()> {
    let play = Play::<State>::new(1)?;
    let name = |who: usize| format!("Nr {who}");
    let strike = |one: &Battle, to| why::not_strike(one, 0, to).map(|no| no.strike("Tam", "It", name));
    let walk = |one: &Battle, to| why::not_walk(one, 0, to).map(|no| no.walk("Tam", 3, name));
    let says = |text: &str| Some(text.to_string());
    let line = |mut one: Battle| {
        (one.pieces[0].strike.aim, one.pieces[0].strike.far) = (Aim::Line, [1, 5]);
        one
    };
    let maps = ["......\n......\n......", "002000\n000000\n001200", "......\n..b...\n1....b"];
    let bow = line(board(&play, "ranger", maps));
    assert_eq!(strike(&bow, [2, 1]), says("It is not in a straight line"));
    assert_eq!(strike(&bow, [2, 0]), says("It is too high up"));
    assert_eq!(strike(&bow, [3, 0]), says("The ground in between is too high"));
    let bow = line(board(&play, "ranger", ["......", FLAT, "1.bb.."]));
    assert_eq!((strike(&bow, [2, 0]), strike(&bow, [3, 0])), (None, says("Nr 1 is in between")));
    let blade = board(&play, "knight", ["...\n.~.", "020\n000", ".b.\n1.b"]);
    assert_eq!(strike(&blade, [1, 1]), says("It is across a corner"));
    assert_eq!(strike(&blade, [2, 0]), says("It is too far away"));
    assert_eq!(walk(&blade, [1, 0]), says("Nobody walks on water"));
    assert_eq!(walk(&blade, [2, 1]), says("Too steep: one step can be climbed, two cannot"));
    assert_eq!((walk(&blade, [0, 1]), walk(&blade, [2, 0])), (None, says("Nr 1 stands there")));
    let high = board(&play, "knight", ["......", "020000", "1b...."]);
    assert_eq!(strike(&high, [1, 0]), says("It is too high up"));
    let mut far = board(&play, "knight", ["......", FLAT, "1....b"]);
    assert_eq!(walk(&far, [4, 0]), says("Too far: 4 steps, and Tam has 3"));
    far.pieces[1].cell = [1, 0];
    assert_eq!(walk(&far, [2, 0]), says("Somebody stands in the way"));
    (far.pieces[0].walked, far.pieces[0].struck) = (true, true);
    assert_eq!(walk(&far, [2, 0]), says("Tam has walked in this round"));
    assert_eq!(strike(&far, [1, 0]), says("Tam has struck in this round"));
    Ok(())
}

/// Nobody on the board stands behind a page, however large the window and the texts are, and however the board is turned.
#[test]
fn nobody_is_behind_a_page() -> Result<()> {
    let names: Vec<String> = Play::<State>::new(1)?.game().world.files::<Field>().keys().cloned().collect();
    for name in names {
        let mut play = Play::<State>::scene(1, &name)?;
        play.until(900, |game| !game.show.is_busy())?;
        // The last one has a hand of cards below.
        for [wide, high, bottom] in
            [[1280., 720., 0.], [1067., 800., 0.], [853., 480., 0.], [960., 720., 0.], [1280., 720., 0.3]]
        {
            for turn in [0, 1, 1, 1] {
                let room = play.game().room(Vec2::new(wide, high), (wide * 0.295).clamp(240., 330.), bottom);
                play.send(Command::Room(room.clone())).send(Command::Turn(turn)).step(1);
                let game = play.game();
                assert!(game.show.fits, "{name} at {wide} x {high}, turned {}", game.show.turned);
            }
        }
    }
    Ok(())
}

/// What is shown is what a click does: a mouse that lies somewhere else only takes the cursor back at first.
#[test]
fn a_click_does_what_is_shown() -> Result<()> {
    let mut play = Play::<State>::scene(1, FIRST)?;
    play.until(900, |game| !game.show.is_busy())?;
    let to = play.game().battle.walks(0)[0];
    let view = |play: &Play<State>, cell| {
        let world = &play.game().world;
        let (camera, lens) = world.all::<Camera>().next().expect("a camera");
        let eye = agentengine_game::Eye { place: world.global(camera), lens: *lens };
        eye.project(show::place(&play.game().battle, cell), Vec2::new(1600., 900.)).expect("it is before the camera")
    };
    let at = view(&play, to);
    play.point(at.x, at.y).step(2);
    assert_eq!((play.game().choice.cursor, &play.game().sight.act), (to, &Act::Walk(to)));
    play.press("w").step(2);
    let (cursor, before) = (play.game().choice.cursor, play.game().battle.clone());
    assert_ne!(cursor, to);
    play.press("mouse left").step(2);
    assert!(play.game().battle == before && play.game().choice.cursor == to);
    play.press("mouse left").step(2);
    assert_eq!(play.game().battle.pieces[0].cell, to);
    Ok(())
}

/// After more than one round "Start over" asks first, and then it is the same battle.
#[test]
fn to_start_over_is_a_question() -> Result<()> {
    let mut play = Play::<State>::scene(1, LONG)?;
    play.until(900, |game| !game.show.is_busy())?;
    let (name, begun) = (play.game().field.name.clone(), play.game().begun.pieces.len());
    play.game_mut().battle.round = 3;
    play.press("escape").step(30).send(Command::Menu(menus::Command::Again)).step(200);
    assert_eq!((play.game().menus.asks, play.game().battle.round), (Some(menus::Question::Again), 3));
    play.send(Command::Menu(menus::Command::Yes)).step(200).until(900, |game| !game.show.is_busy())?;
    assert_eq!((play.game().battle.round, &play.game().field.name), (1, &name));
    assert_eq!(play.game().battle.pieces.len(), begun);
    Ok(())
}
