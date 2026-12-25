//! What has to be true. `cargo test --release odds -- --nocapture` tells how often each kind of player wins against each
//! foe, with every level of difficulty.
#![cfg(test)]
use super::duels::{self, Foe, TUNE};
use super::rules::{Being, CARDS, Duel, FOE, HOME, Isle, Mind, Told, YOU, card};
use super::state::{Command, State};
use crate::kit::menus;
use agentengine_game::prelude::*;

fn foes() -> Vec<Foe> {
    let play = Play::<State>::new(1).unwrap();
    duels::all(&play.game().world).into_iter().map(|(_, foe)| foe).collect()
}
/// A whole duel of two minds. `gifts` are the cards that the player has won before.
fn duel(foe: &Foe, ease: usize, you: &Mind, gifts: &[&str], seed: u64) -> (Duel, usize) {
    let random = &mut Random::new(seed);
    let ease = &TUNE.get().ease[ease];
    let mut deck = duels::cards(&TUNE.get().deck);
    deck.extend(gifts.iter().map(|name| name.to_string()));
    let mut duel = Duel::new(&foe.rows, foe.rounds, foe.tide, [deck, duels::cards(&foe.deck)], random);
    duel.sides[FOE].more = foe.more + ease.more;
    let mind = Mind { errs: (foe.mind.errs + ease.errs).max(0.), ..foe.mind.clone() };
    let (mut told, mut moves) = (Vec::new(), 0);
    duel.begin(&mut told);
    while !duel.over {
        match if duel.turn == FOE { &mind } else { you }.think(&duel, random) {
            Some((index, at)) => assert!(duel.play(index, at, &mut told), "it thinks of what is allowed"),
            None => duel.end_turn(&mut told),
        }
        moves += 1;
        assert!(moves < 300, "a duel without an end");
    }
    (duel, moves)
}

/// `Y` is at [1, 0] and `F` at [3, 2] of this one, which has the letters of `duels`.
fn isle(rows: &str) -> Duel {
    Duel::new(rows, 3, None, [vec![], vec![]], &mut Random::new(1))
}
fn put(isle: &mut Isle, name: &str, side: usize, at: [i32; 2]) -> Vec<Told> {
    assert!(isle.can(card(name), side, at), "{name} cannot go on {at:?}");
    let mut told = Vec::new();
    isle.play(name, side, at, &mut told);
    told
}
fn strength(isle: &Isle, at: [i32; 2]) -> Option<(usize, i32)> {
    isle.being(at).map(|Being { side, strength, .. }| (*side, *strength))
}

#[test]
fn rules() {
    let rows = "gggFg\nwghgg\ngYggg";
    let mut now = isle(rows).isle;
    // Beside the own side, on land, on a free cell.
    let cells = |isle: &Isle, name: &str, side| isle.cells(card(name), side);
    assert_eq!(cells(&now, "mouse", YOU), [[0, 0], [2, 0], [1, 1]]);
    assert_eq!(cells(&now, "frog", YOU), [[0, 0], [2, 0], [0, 1], [1, 1]]);
    assert_eq!(cells(&now, "bee", YOU).len(), 12);
    // Stronger ones take the weaker ones beside them, but no equal ones, no snail and no home.
    put(&mut now, "mouse", YOU, [1, 1]);
    assert_eq!(put(&mut now, "mouse", FOE, [2, 2]).len(), 1);
    assert_eq!(strength(&now, [1, 1]), Some((YOU, 2)));
    assert_eq!(put(&mut now, "ogre", FOE, [1, 2]).last(), Some(&Told::Takes { at: [1, 1], side: FOE }));
    put(&mut now, "snail", YOU, [2, 0]);
    put(&mut now, "mouse", FOE, [2, 1]);
    assert_eq!(strength(&now, [2, 1]), Some((FOE, 3)), "one more on hills");
    assert_eq!(strength(&now, [2, 0]), Some((YOU, 2)));
    // Whoever comes helps and scares first, and takes then. Courage takes too.
    put(&mut now, "spiky", YOU, [3, 0]);
    assert_eq!(strength(&now, [2, 1]), Some((YOU, 2)));
    put(&mut now, "ladybug", YOU, [3, 1]);
    assert_eq!(strength(&now, [2, 1]), Some((YOU, 3)));
    put(&mut now, "courage", YOU, [2, 1]);
    assert_eq!(strength(&now, [2, 2]), Some((YOU, 2)));
    // Without any strength somebody leaves, and on water whoever cannot swim.
    put(&mut now, "spark", FOE, [2, 2]);
    assert_eq!(now.being([2, 2]), None);
    put(&mut now, "flood", FOE, [3, 0]);
    assert_eq!((now.being([3, 0]), now.spot([3, 0]).unwrap().land), (None, 'w'));
    put(&mut now, "fish", YOU, [3, 0]);
    assert_eq!(strength(&now, [3, 0]), Some((YOU, 3)));
    put(&mut now, "bridge", YOU, [0, 1]);
    assert_eq!(now.spot([0, 1]).unwrap().land, 'g');

    // The foe begins each round. Slimes grow, energy comes, and after the last turn the island is counted.
    let mut duel = isle(rows);
    let mut told = Vec::new();
    duel.sides[YOU].hand = ["slime", "ogre"].map(String::from).to_vec();
    duel.begin(&mut told);
    assert_eq!((duel.turn, duel.round, duel.power(YOU)), (FOE, 1, 2));
    duel.end_turn(&mut told);
    assert!(!duel.play(1, [1, 1], &mut told), "it costs more than there is");
    assert!(duel.play(0, [1, 1], &mut told) && !duel.play(0, [2, 0], &mut told));
    for _ in 0..4 {
        duel.end_turn(&mut told);
    }
    assert_eq!((strength(&duel.isle, [1, 1]), duel.sides[YOU].energy), (Some((YOU, 3)), 4));
    duel.end_turn(&mut told);
    assert_eq!((duel.over, duel.winner(), told.last()), (true, YOU, Some(&Told::Over)));

    // The tide takes the sand, and everybody on it who cannot swim.
    let mut duel = isle("ddF\nYdd");
    duel.tide = Some(1);
    duel.begin(&mut told);
    put(&mut duel.isle, "mouse", YOU, [1, 0]);
    put(&mut duel.isle, "frog", FOE, [1, 1]);
    duel.end_turn(&mut told);
    duel.end_turn(&mut told);
    assert_eq!(duel.isle.beings().map(|(at, _)| at).collect::<Vec<_>>(), [[0, 0], [1, 1], [2, 1]]);
    assert!(duel.isle.all().all(|(_, spot)| spot.land != 'd'));
}

/// A card nobody can understand, see or use is a mistake in the table.
#[test]
fn cards() {
    let foes = foes();
    for (name, card) in CARDS.get().iter().filter(|(name, _)| *name != HOME) {
        let text = card.text();
        assert!(!card.name.is_empty() && text.len() < 62, "{name}: `{text}` is too long for the card");
        assert!((1..=6).contains(&card.cost), "{name}: nobody has so much energy");
        assert!(card.strength.is_some() || !card.does.is_empty(), "{name} does nothing");
        let used = |foe: &Foe| foe.deck.contains_key(name) || foe.gifts.contains(name);
        assert!(TUNE.deck.contains_key(name) || foes.iter().any(used), "{name} is in no deck");
    }
}

#[test]
fn odds() {
    let count = std::env::var("DUELS").ok().and_then(|text| text.parse().ok()).unwrap_or(40);
    let players = [("beginner", 14., 0.), ("average", 5., 0.3), ("good", 0., 0.7)];
    println!("{:20} {:10} {}", "", "", players.map(|(name, ..)| format!("{name:>22}")).join(""));
    let foes = foes();
    for (number, foe) in foes.iter().enumerate() {
        // A card of each foe before this one.
        let gifts: Vec<&str> = foes[..number].iter().map(|foe| &*foe.gifts[1]).collect();
        for ease in 0..3 {
            let mut line = format!("{:20} {:10} ", foe.title, TUNE.get().ease[ease].name);
            for (_, errs, care) in players {
                let you = Mind { errs, care };
                let all: Vec<_> = (0..count).map(|seed| duel(foe, ease, &you, &gifts, seed as u64 + 1).0).collect();
                let won = all.iter().filter(|duel| duel.winner() == YOU).count() * 100 / count;
                let held = |side| all.iter().map(|duel| duel.isle.held(side)).sum::<i32>() as f32 / count as f32;
                line += &format!("{won:7}% {:5.1}:{:4.1}  ", held(YOU), held(FOE));
                // Whoever plays well can win everywhere, and never surely.
                assert!(count < 40 || errs > 0. || (10..100).contains(&won), "{line}");
            }
            println!("{line}");
        }
    }
}

/// From the title to the end of a duel, with nothing but keys in one turn and a gamepad in the next.
#[test]
fn a_duel_with_keys() -> Result<()> {
    let mut play = Play::<State>::new(3)?;
    play.step(60).press("enter").step(240);
    assert_eq!((play.game().menus.page, &*play.game().foe), (menus::Page::Game, "1-mim"));
    let mut turns = 0;
    while !play.game().menus.is_over() && turns < 60 {
        let keys = [["right", "enter", "up", "e"], ["pad right", "pad south", "pad up", "pad north"]];
        let [right, choose, up, end] = keys[turns % 2];
        let wait = |game: &State| game.is_turn() || !game.gifts.is_empty() || game.menus.is_over();
        play.until(3000, wait)?;
        // Through the hand, and the best cell comes by itself.
        for _ in 0..7 {
            if play.game().gifts.is_empty() && play.game().is_turn() {
                play.press(right).step(3).press(choose).step(3);
                if play.game().held {
                    play.press(up).step(3).press(choose).until(600, wait)?;
                }
            }
        }
        if play.game().gifts.is_empty() {
            play.press(end).step(2);
        } else {
            play.step(60).press(right).step(5).press(choose).step(200);
        }
        turns += 1;
    }
    assert!(play.game().duel.over && play.game().menus.is_over(), "{turns} turns");
    assert!(play.game().duel.isle.held(YOU) > 3);
    play.check()
}

/// A card is dragged to a cell, clicked there, and put back.
#[test]
fn a_card_with_the_mouse() -> Result<()> {
    let mut play = Play::<State>::scene(2, "1-mim")?;
    play.until(1500, State::is_turn)?;
    play.step(90);
    let pixels = |at: Vec2| (800. + at.x * 100., 450. - at.y * 100.);
    let place = |play: &Play<State>, index: usize| {
        let game = play.game();
        let card = crate::kit::cards::cards(&game.world, game.pile("hand"))[index];
        pixels(game.world.get::<crate::kit::cards::Card>(card).unwrap().way.at)
    };
    for drag in [true, false] {
        let game = play.game();
        let index = (0..game.duel.sides[YOU].hand.len()).find(|index| {
            let card = card(&game.duel.sides[YOU].hand[*index]);
            card.strength.is_some() && card.cost == 1
        });
        let Some(index) = index else { break };
        let (own, held) =
            (game.duel.isle.cells(card(&game.duel.sides[YOU].hand[index]), YOU)[0], game.duel.isle.held(YOU));
        let (from, to) = (place(&play, index), pixels(crate::kit::board::middle(&game.world, own)));
        play.point(from.0, from.1).step(2).hold("mouse left").step(2);
        assert!(play.game().held);
        if !drag {
            // Back with the other button, and once more.
            play.release("mouse left").step(2).press("mouse right").step(2);
            assert!(!play.game().held);
            play.press("mouse left").step(2);
        }
        play.point(to.0, to.1).step(2);
        assert_eq!((play.game().aim, play.game().preview().is_empty()), (Some(own), false));
        if drag {
            play.release("mouse left").step(2);
        } else {
            play.press("mouse left").step(2);
        }
        assert!(play.game().duel.isle.held(YOU) > held && !play.game().held);
        play.step(120);
    }
    play.check()
}

/// The long evening goes on with a card more after each victory, and ends with the first defeat.
#[test]
fn the_long_evening() -> Result<()> {
    let mut play = Play::<State>::new(5)?;
    play.step(30).send(Command::Menu(menus::Command::Entry("evening".into()))).step(300);
    assert!(play.game().is_evening());
    // All of them, and the first one again.
    let foes = duels::all(&play.game().world);
    for (wins, (foe, _)) in foes.iter().chain(&foes[..1]).enumerate() {
        assert_eq!((play.game().evening.wins, &play.game().foe), (wins, foe));
        play.game_mut().duel.over = true;
        for spot in &mut play.game_mut().duel.isle.spots {
            spot.being.iter_mut().for_each(|being| being.side = usize::from(wins == foes.len()));
        }
        play.step(600);
        if wins < foes.len() {
            assert_eq!(play.game().gifts.len(), 3);
            play.press("right").step(5).press("enter").step(500);
        }
    }
    assert!(play.game().menus.is_over() && play.game().evening.wins == 0);
    assert!(play.kept::<u32>("evening")?.is_some_and(|best| best >= 30));
    play.check()
}
