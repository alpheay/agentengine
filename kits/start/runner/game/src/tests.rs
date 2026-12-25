//! What must stay true. That every piece of the way can be passed is the first of them.
#![cfg(test)]

use super::state::{Course, Ending, Mode, State};
use super::way::Piece;
use crate::kit::menus::Page;
use crate::kit::saves::Progress;
use agentengine_game::prelude::*;

/// A run in which the fox plays by itself, over a way of its own.
fn runs(scene: &str, change: impl FnOnce(&mut Course)) -> Result<Play<State>> {
    let mut play = Play::<State>::scene(1, scene)?;
    let game = play.game_mut();
    game.auto = true;
    let one = game.world.first::<Course>().map(|(one, _)| one).expect("a course");
    change(game.world.get_mut::<Course>(one).unwrap());
    Ok(play)
}
/// Until it is so far, or it is over. What went wrong comes back.
fn passes(play: &mut Play<State>, metres: f32) -> Option<String> {
    for _ in 0..60 * 600 {
        let game = play.step(1).game();
        if game.run.hits > 0 || game.run.ends == Some(Ending::Down) {
            let piece = game.way.piece_at(game.run.metres).unwrap_or("nothing").to_owned();
            return Some(format!("hurt in `{piece}` at {} metres, {:.1} fast", game.run.metres, game.run.speed));
        }
        if game.run.metres >= metres || game.run.ends.is_some() {
            return None;
        }
    }
    Some("it never comes to an end".into())
}

/// All of them at once, because there are many.
fn each_goes_well<T: Sync + Clone + std::fmt::Debug>(
    all: Vec<T>,
    run: impl Fn(T) -> Result<Option<String>> + Sync,
) -> Result<()> {
    let run = &run;
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let some = all.chunks(all.len().div_ceil(6)).map(|some| {
            scope.spawn(move || {
                let wrong = |one: &T| run(one.clone()).unwrap_or_else(|fault| Some(fault.to_string()));
                some.iter().filter_map(|one| Some(format!("{one:?}: {}", wrong(one)?))).collect::<Vec<_>>()
            })
        });
        some.collect::<Vec<_>>().into_iter().flat_map(|one| one.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

/// The pilot runs over each of them, as slow and as fast as it can come. So a new piece proves itself.
#[test]
fn every_piece_can_be_passed() -> Result<()> {
    let play = Play::<State>::scene(1, "endless")?;
    let pieces = play.game().world.files::<Piece>();
    let pieces: Vec<(String, [f32; 3])> =
        pieces.iter().map(|(name, piece)| (name.clone(), [piece.slow, piece.fast, piece.long() as f32])).collect();
    let mut tries = Vec::new();
    for (name, [slow, fast, long]) in &pieces {
        let mut speeds = [5.4_f32, 8., 11., 14.5].map(|speed| speed.clamp(*slow, *fast)).to_vec();
        speeds.dedup();
        tries.extend(speeds.into_iter().map(|speed| (name.clone(), speed, *long)));
    }
    each_goes_well(tries, |(name, speed, long)| {
        let mut play = runs("endless", |course| {
            (course.speed, course.first, course.pieces) = ([speed; 2], vec![name], vec!["hill".into()]);
        })?;
        Ok(passes(&mut play, long + 12.))
    })
}

#[test]
fn every_run_ends_at_home_with_three_stars() -> Result<()> {
    each_goes_well(vec!["meadow", "hill", "stones"], |scene| {
        let mut play = runs(scene, |_| {})?;
        if let Some(wrong) = passes(&mut play, f32::MAX) {
            return Ok(Some(wrong));
        }
        // The house stands on the same ground as the fox before it.
        let feet = |game: &State, one: Entity| game.world.get::<Transform2>(one).map(|place| place.position.y.round());
        let game = play.step(60).game();
        let (fox, house) = (game.runner().unwrap(), game.world.find("house"));
        if feet(game, fox) != house.and_then(|house| feet(game, house)) {
            return Ok(Some("the fox and the house are not on the same ground".into()));
        }
        let stars = play.step(30).game().menus.outcome.as_ref().and_then(|outcome| outcome.stars);
        Ok((stars != Some(3)).then(|| format!("{stars:?} stars with {} gems", play.game().run.gems)))
    })
}

/// One way for each pace. `RUNS=96 cargo test way_without_end` tries many more.
#[test]
fn the_way_without_end_is_always_possible() -> Result<()> {
    let some = std::env::var("RUNS").ok().and_then(|many| many.parse().ok()).unwrap_or(3);
    each_goes_well((1..=some).collect(), |dice| {
        let mut play = runs("endless", |course| course.dice = dice)?;
        play.game_mut().mode = [Mode::Calm, Mode::Brisk, Mode::Wild][dice as usize % 3];
        Ok(passes(&mut play, 800.))
    })
}

#[test]
fn a_mistake_in_a_piece_is_told_with_its_place() {
    let told =
        |text: &str| Piece::read("pieces/x.txt", text).map(|piece| piece.ends).map_err(|faults| faults[0].to_string());
    assert_eq!(told("# up\nfrom 200\n\n.../##\n######"), Ok([0, 1]));
    let faults = [
        ("form 200\n\n####", "pieces/x.txt:1", "nobody knows the word `form`"),
        ("from here\n\n####", "pieces/x.txt:1", "`here` is no number"),
        ("..?.\n####", "pieces/x.txt:1", "`?` in column 3"),
        ("####.~", "pieces/x.txt:1", "ends without two cells"),
        ("\n.../##\n###.##", "pieces/x.txt:2", "column 4 has no ground below"),
        ("\n##/##\n#####", "pieces/x.txt:2", "column 3 begins below the ground"),
    ];
    for (text, place, cause) in faults {
        let fault = told(text).unwrap_err();
        assert!(fault.contains(place) && fault.contains(cause), "{fault}");
    }
}

#[test]
fn a_heart_saves_the_fox_once() -> Result<()> {
    let mut play = Play::<State>::scene(1, "endless")?;
    let hearts = play.step(1).game().run.cherries;
    // Nobody presses the key, so it runs against the first thing that stands there.
    for n in 1..=hearts {
        play.until(900, |game| game.run.hits == n)?;
        assert!(play.game().run.ends.is_none() && play.game().run.safe > 0);
    }
    play.until(900, |game| game.run.ends == Some(Ending::Down))?;
    play.until(300, |game| game.menus.page == Page::End)?;
    // How far it was is kept, and the one key is enough to go on.
    let metres = play.game().run.metres.floor();
    let kept: Progress = play.kept("progress")?.expect("progress");
    assert_eq!(kept.levels["endless"].score, Some(f64::from(metres)));
    play.step(90).press("space").until(300, |game| game.run.ends.is_none() && game.run.metres < 20.)?;
    assert_eq!((play.game().run.best, play.game().run.cherries), (metres, hearts));
    Ok(())
}

#[test]
fn gems_become_a_heart_and_animals_in_a_row_are_worth_more() -> Result<()> {
    let mut play = runs("endless", |course| course.first = vec!["opossums".into(); 9])?;
    let (each, hearts) = (Mode::Brisk.numbers().gems, play.step(1).game().run.cherries);
    let (mut chain, mut worth) = (0, Vec::new());
    while play.game().run.gems < each {
        let (gems, game) = (play.game().run.gems, play.step(1).game());
        if game.run.chain > chain {
            worth.push((game.run.chain, game.run.gems - gems));
        }
        chain = game.run.chain;
    }
    assert_eq!(play.game().run.cherries, hearts + 1);
    assert!(worth.contains(&(1, 5)) && worth.contains(&(2, 10)), "{worth:?}");
    Ok(())
}

#[test]
fn the_same_keys_give_the_same_way() -> Result<()> {
    let run = |keys: u32| -> Result<(u64, Vec<(i32, String)>)> {
        let mut play = Play::<State>::scene(7, "endless")?;
        for _ in 0..keys {
            play.hold("space").step(12).release("space").step(38);
        }
        Ok((play.hash(), play.game().way.made.clone()))
    };
    assert_eq!(run(9)?, run(9)?);
    Ok(())
}
