//! What has to stay true: each sector can be won, a saved game goes on in the same way, and the rules hold.
#![cfg(test)]
use super::arms::{self, Draw};
use super::state::{Command, State, machines};
use crate::kit::health::Health;
use crate::kit::menus::{self, End};
use crate::kit::saves;
use crate::kit::shoot::{Gun, Wish};
use agentengine_game::prelude::*;

/// Begin a sector as from the list of levels.
fn begin(scene: &str) -> Result<Play<State>> {
    let mut play = Play::<State>::new(1)?;
    play.send(Command::Menu(menus::Command::Play(scene.into())));
    play.until(300, |game| game.menus.playing == scene && !game.menus.is_open())?;
    Ok(play)
}

/// The pilot plays it to the end, as easy as it is for visitors.
fn is_won(scene: &str) -> Result<()> {
    let mut play = begin(scene)?;
    play.send(Command::Grade("easy".into()));
    play.game_mut().pilot = true;
    let end = play.until(20_000, |game| game.menus.outcome.is_some());
    let game = play.game();
    let told = format!("{scene}: {} machines, {}, `{}`", game.run.fallen, end.is_ok(), game.run.task);
    assert_eq!(game.menus.outcome.as_ref().map(|outcome| outcome.end), Some(End::Won), "{told}");
    Ok(())
}

#[test]
fn the_dock_is_won() -> Result<()> {
    is_won("dock")
}
#[test]
fn the_laboratories_are_won() -> Result<()> {
    is_won("labs")
}
#[test]
fn the_garden_is_won() -> Result<()> {
    is_won("garden")
}
#[test]
fn the_roof_is_won() -> Result<()> {
    is_won("roof")
}

/// Whoever saves in the middle of a fight finds the same fight again.
#[test]
fn a_saved_game_goes_on_in_the_same_way() -> Result<()> {
    let mut play = begin("dock")?;
    play.game_mut().pilot = true;
    play.until(6000, |game| machines(&game.world).count() > 1)?;
    let saves = |play: &mut Play<State>, what| {
        play.send(Command::Menu(menus::Command::Saves(what))).step(1);
    };
    saves(&mut play, saves::Command::Save("1".into()));
    // The same moment is counted by what was played, because the page of the menu takes time too.
    let then = play.game().menus.saves.played + 6.;
    let seen = |game: &State| {
        let at = game.player().map(|who| game.world.global(who).origin);
        (at, game.run.clone(), machines(&game.world).map(|(_, at)| at).collect::<Vec<_>>())
    };
    play.until(600, |game| game.menus.saves.played > then)?;
    let first = seen(play.game());
    saves(&mut play, saves::Command::Load("1".into()));
    saves(&mut play, saves::Command::Yes);
    play.until(300, |game| game.menus.saves.played < then)?;
    play.until(900, |game| game.menus.saves.played > then)?;
    assert_eq!(seen(play.game()), first);
    Ok(())
}

/// The base of recordings, saved games and bug reports. The pages around the game are left out: their table can be another
/// one when tests of several games run in one program.
#[test]
fn the_same_seed_gives_the_same_game() -> Result<()> {
    let ends = || -> Result<Vec<Value>> {
        let mut play = begin("garden")?;
        play.game_mut().pilot = true;
        play.step(1500);
        ["world", "physics", "run", "random"].iter().map(|part| play.value(part)).collect()
    };
    assert!(ends()? == ends()?, "the same commands gave another game");
    Ok(())
}

#[test]
fn weapons_are_carried_on_and_ammunition_is_shared_out() -> Result<()> {
    let mut play = begin("labs")?;
    let places = |play: &Play<State>| -> Vec<(u32, bool)> {
        arms::all(&play.game().world).iter().map(|(_, held, own, _)| (own.place, *held)).collect()
    };
    assert_eq!(places(&play), [(1, true), (2, false)], "what the scene gives");
    play.send(Command::Draw(Draw::Next)).step(30);
    assert_eq!(places(&play), [(1, false), (2, true)]);
    play.send(Command::Draw(Draw::Last)).step(30);
    assert_eq!(places(&play), [(1, true), (2, false)]);
    // A box fills the shotgun and leaves the pistol alone, which never runs out.
    let spare = |play: &Play<State>| arms::all(&play.game().world)[1].3.spare;
    assert_eq!(spare(&play), Some(12));
    let at = play.game().player().map(|who| play.game().world.global(who).origin).unwrap_or_default();
    let game = play.game_mut();
    let near = game.world.all::<crate::kit::pickup::Pickup>().find(|(_, own)| own.what == "ammo").map(|(one, _)| one);
    let near = near.expect("there is ammunition in the laboratories");
    game.world.insert(near, Transform::at(at));
    play.step(60);
    assert_eq!(spare(&play), Some(18));
    // Who pulls the trigger of an empty weapon has another one a moment later.
    play.send(Command::Draw(Draw::Next)).step(30);
    let game = play.game_mut();
    game.world.each::<&mut Gun>(|_, gun| {
        if gun.spare.is_some() {
            (gun.shots, gun.spare) = (0, Some(0));
        }
    });
    play.step(30);
    assert_eq!(places(&play), [(1, false), (2, true)], "it stays as long as nobody shoots");
    play.send(Command::Shoot(Wish { shoot: true, reload: false })).step(30);
    assert_eq!(places(&play), [(1, true), (2, false)]);
    Ok(())
}

#[test]
fn a_shot_hurts_a_machine_and_a_fall_ends_the_game() -> Result<()> {
    let mut play = begin("dock")?;
    play.set("run/begun", true)?;
    play.game_mut().pilot = true;
    play.until(6000, |game| game.run.fallen > 0)?;
    assert!(play.game().run.score >= 100);
    play.game_mut().pilot = false;
    let who = play.game().player().expect("somebody plays");
    play.game_mut().world.get_mut::<Health>(who).expect("he has a health").lost = 100.;
    play.step(60);
    assert_eq!(play.game().menus.outcome.as_ref().map(|outcome| outcome.end), Some(End::Lost));
    Ok(())
}
