//! The computer as a player. It tries what it could do in this turn on copies of the battle, keeps the best few
//! ways to go on, and takes the first one that nothing beats. It knows its own cards, but neither yours nor
//! those that it would draw.
use crate::data::{Data, Ground, Target};
use crate::rules::{Act, Battle, Side};

/// What to do until the end of the turn.
pub fn plan(data: &Data, battle: &Battle) -> Vec<Act> {
    let side = battle.turn;
    let wits = battle.army(data, side).wits.max(1);
    let mut best = (value(data, battle, side), Vec::new());
    let mut open = vec![(best.0, battle.clone(), Vec::new())];
    while !open.is_empty() {
        let mut next: Vec<(f32, Battle, Vec<Act>)> = Vec::new();
        for (_, battle, done) in &open {
            for act in battle.acts(data) {
                let draws = match act {
                    Act::Play { card, .. } => data.card(&battle.cards(side).hand[card]).draw,
                    _ => 0,
                };
                let mut after = battle.clone();
                if draws > 0 {
                    // Look at the new cards before deciding on the rest.
                    let worth = value(data, battle, side) + 0.8 * draws as f32 * battle.energy.min(2) as f32;
                    if worth > best.0 {
                        best = (worth, [done.as_slice(), &[act]].concat());
                    }
                    continue;
                }
                if after.act(data, &act).is_err() {
                    continue;
                }
                let worth = value(data, &after, side);
                let least = if next.len() < wits { f32::MIN } else { next.last().map_or(f32::MIN, |last| last.0) };
                if worth <= least || next.iter().any(|(other, ..)| (*other - worth).abs() < 1e-4) {
                    continue;
                }
                let acts = [done.as_slice(), &[act]].concat();
                if worth > best.0 + 1e-3 {
                    best = (worth, acts.clone());
                }
                let place = next.partition_point(|(other, ..)| *other >= worth);
                next.insert(place, (worth, after, acts));
                next.truncate(wits);
            }
        }
        open = next;
    }
    let mut acts = best.1;
    let draws = |act: &Act| matches!(act, Act::Play { card, .. } if battle.cards(side).hand.get(*card).is_some_and(|name| data.card(name).draw > 0));
    if !acts.last().is_some_and(draws) {
        acts.push(Act::End);
    }
    acts
}

/// How good it looks for a side at the end of its turn.
fn value(data: &Data, battle: &Battle, side: Side) -> f32 {
    if let Some(winner) = battle.over {
        return if winner == side { 1000. } else { -1000. };
    }
    let mut sum = 0.;
    for (_, own) in battle.side(side) {
        let kind = data.kind(&own.kind);
        sum += 6. + own.health as f32 * 1.1;
        let mut threat = 0;
        let mut nearest = i32::MAX;
        for (_, other) in battle.side(side.other()) {
            let them = data.kind(&other.kind);
            let far = own.at.far(other.at);
            nearest = nearest.min(far);
            if far <= them.reach + them.speed && (far > them.reach || battle.sees(other.at, own.at)) {
                threat += them.strength;
            }
        }
        let fire = if battle.ground(own.at) == Ground::Fire { data.rules.burn } else { 0 };
        let cover = if battle.ground(own.at) == Ground::Thicket { data.rules.cover } else { 0 };
        let harm = (threat + fire - own.shield - cover).max(0);
        // To be in reach is a price, and to fall a high one.
        sum -= 0.28 * harm.min(own.health) as f32 + if harm >= own.health { 1.5 } else { 0. };
        sum -= 0.9 * fire as f32;
        // Go where the own strength counts, but no nearer than needed.
        sum -= 0.45 * (nearest - kind.reach).max(0) as f32 + 0.1 * (kind.reach - nearest).max(0) as f32;
    }
    for (_, other) in battle.side(side.other()) {
        sum -= 7. + other.health as f32 * 1.3 + other.shield as f32 * 0.4;
        if battle.ground(other.at) == Ground::Fire {
            sum += 0.8 * data.rules.burn.min(other.health) as f32;
        }
    }
    // A card without any use is worth more in the pile than energy is.
    sum - 0.02
        * battle.energy as f32
        * f32::from(battle.cards(side).hand.iter().any(|c| data.card(c).target == Target::Enemy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::DATA;
    use std::time::Instant;

    /// Plays until somebody has won: who, in which round, and how many acts it took.
    fn game(board: usize, seed: u64) -> (Side, u32, u32) {
        let mut battle = Battle::new(&DATA, board, seed);
        battle.begin(&DATA);
        let mut acts = 0;
        loop {
            for act in plan(&DATA, &battle) {
                battle.act(&DATA, &act).unwrap_or_else(|why| panic!("board {board}, seed {seed}: {act:?}: {why}"));
                acts += 1;
                if let Some(side) = battle.over {
                    return (side, battle.round, acts);
                }
            }
            assert!(battle.round < 40, "board {board}, seed {seed} does not end");
        }
    }

    /// `cargo test two_hundred -- --nocapture` shows the table.
    #[test]
    fn the_computer_plays_two_hundred_games_against_itself() {
        let start = Instant::now();
        let games: Vec<(usize, u64)> = (0..200).map(|i| (i % DATA.boards.len(), i as u64)).collect();
        let results: Vec<(usize, (Side, u32, u32))> = std::thread::scope(|scope| {
            let threads: Vec<_> = games
                .chunks(50)
                .map(|part| scope.spawn(|| part.iter().map(|(b, s)| (*b, game(*b, *s))).collect::<Vec<_>>()))
                .collect();
            threads.into_iter().flat_map(|thread| thread.join().expect("a game went wrong")).collect()
        });
        let took = start.elapsed();
        let mut fair = Vec::new();
        for (board, plan) in DATA.boards.iter().enumerate() {
            let of: Vec<_> = results.iter().filter(|(b, _)| *b == board).map(|(_, r)| r).collect();
            let won = of.iter().filter(|r| r.0 == Side::You).count();
            let mean =
                |pick: fn(&(Side, u32, u32)) -> u32| of.iter().map(|r| pick(r)).sum::<u32>() as f32 / of.len() as f32;
            println!(
                "{:<11} {} games, {won} won by the left side, {:.1} rounds, {:.0} acts",
                plan.name,
                of.len(),
                mean(|r| r.1),
                mean(|r| r.2)
            );
            fair.push(won as f32 / of.len() as f32);
        }
        println!("200 games in {:.2} s", took.as_secs_f32());
        // As good as each other, the left side has more energy: easy at first, and nearly even at the end.
        assert!(fair[0] > 0.9 && (0.35..0.75).contains(&fair[2]), "{fair:?}");
        assert!(fair.is_sorted_by(|a, b| a > b), "{fair:?}");
        // The same seed gives the same game.
        assert_eq!(game(2, 5), game(2, 5));
    }
}
