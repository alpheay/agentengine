//! What the dead think, and what a good player would do. Both try everything on copies of the battle and take what
//! leaves the best board.
use super::rules::{AROUND, Battle, Goal, LANTERN, Side, add, way};
use crate::kit::grid::Cell;
use agentengine_game::prelude::*;
use std::collections::{BTreeMap, VecDeque};

/// How good a board is for us. `dodge` is what a hero counts for the dead, because heroes walk away.
fn worth(battle: &Battle, dodge: f64) -> f64 {
    let needed = |kind: &str| matches!(&battle.goal, Goal::Protect(name) | Goal::Escort(name) if name == kind);
    let sum = battle.pieces.iter().filter(|piece| piece.is_here() && !piece.is_solid()).map(|piece| {
        let left = f64::from(piece.health);
        match piece.side {
            Side::Us if needed(&piece.kind) => 9. + 3. * left,
            Side::Us => dodge * (4. + 1.8 * left),
            Side::Them if matches!(&battle.goal, Goal::Fell(name) if *name == piece.kind) => -5. - 2.5 * left,
            Side::Them => -2.5 - 1.2 * left,
            Side::Nobody if needed(&piece.kind) => 7. + 3. * left,
            Side::Nobody if piece.kind == LANTERN => 2.5 + 1.5 * left,
            Side::Nobody => 0.,
        }
    });
    sum.sum::<f64>() + battle.won.map_or(0., |won| if won { 60. } else { -60. })
}

/// Steps from every cell to the nearest of these, whoever stands in between.
fn distances(battle: &Battle, to: impl Iterator<Item = Cell>) -> BTreeMap<Cell, i32> {
    let mut known: BTreeMap<Cell, i32> = to.map(|cell| (cell, 0)).collect();
    let mut open: VecDeque<Cell> = known.keys().copied().collect();
    while let Some(cell) = open.pop_front() {
        for next in AROUND.map(|way| add(cell, way)) {
            let (here, there) = (battle.spot(cell), battle.spot(next));
            let solid = battle.at(next).is_some_and(|who| battle.pieces[who].side == Side::Nobody);
            if !there.ground.is_deadly()
                && (there.height - here.height).abs() <= 1
                && !solid
                && !known.contains_key(&next)
            {
                known.insert(next, known[&cell] + 1);
                open.push_back(next);
            }
        }
    }
    known
}

/// How far each cell is from where `who` could strike one of these: whoever shoots does not have to stand beside
/// them. Without this the dead would wait on their hill as long as nobody comes. Where no way leads there, the way of a
/// bird counts, so that they come to the edge at least.
fn way_to_strike(battle: &Battle, who: usize, wanted: &[Cell]) -> impl Fn(Cell) -> f64 + use<> {
    let mut there = battle.clone();
    let from: Vec<Cell> = battle
        .cells()
        .filter(|cell| !battle.spot(*cell).ground.is_deadly() && battle.at(*cell).is_none_or(|other| other == who))
        .filter(|cell| {
            there.pieces[who].cell = *cell;
            let hits = |to| there.hits(who, to).iter().any(|(cell, _)| wanted.contains(cell));
            there.targets(who).into_iter().any(hits)
        })
        .collect();
    let (steps, wanted) = (distances(battle, from.into_iter()), wanted.to_vec());
    move |cell| {
        let bird = || wanted.iter().map(|to| way(cell, *to).map(i32::abs).iter().sum::<i32>()).min().unwrap_or(0);
        steps.get(&cell).map_or_else(|| 12. + f64::from(bird()), |steps| f64::from(*steps))
    }
}

/// One of the dead walks, and says where it will strike. `clever` is how often it does the best that it knows.
pub fn think(battle: &mut Battle, who: usize, clever: f64, random: &mut Random) {
    const DODGE: f64 = 0.55;
    const SPREAD: f64 = 1.2;
    // For each step, if it cannot strike anybody yet. More than a hill is worth, or it would stay there.
    const NEARER: f64 = 0.6;
    if !battle.pieces[who].is_here() || battle.won.is_some() {
        return;
    }
    let mut now = battle.clone();
    now.told.clear();
    let before = worth(&now, DODGE);
    let own = if now.pieces[who].body.bursts { 2.5 + 1.2 * f64::from(now.pieces[who].health) } else { 0. };
    // Where the others will strike.
    let planned: Vec<Cell> = now
        .side(Side::Them)
        .filter_map(|(other, piece)| Some(now.hits(other, add(piece.cell, piece.plan?))))
        .flatten()
        .map(|(cell, _)| cell)
        .collect();
    let wanted = now.pieces.iter().filter(|piece| {
        piece.is_here()
            && (piece.side == Side::Us
                || piece.kind == LANTERN
                || matches!(&now.goal, Goal::Protect(name) if *name == piece.kind))
    });
    let near = way_to_strike(&now, who, &wanted.map(|piece| piece.cell).collect::<Vec<_>>());
    let start = now.pieces[who].cell;
    let mut ways: Vec<(f64, Cell, Option<Cell>)> = Vec::new();
    for cell in std::iter::once(start).chain(now.walks(who)) {
        let spot = now.spot(cell);
        let mut stands = 0.2 * f64::from(spot.height) - if spot.fire > 0 { 2.5 } else { 0. };
        stands -= 2. * f64::from(planned.contains(&cell))
            + 2. * f64::from(now.later.iter().any(|(_, piece)| piece.cell == cell));
        for beside in AROUND.map(|way| add(cell, way)) {
            stands -= 0.3 * f64::from(now.spot(beside).ground.is_deadly());
            stands -=
                0.6 * f64::from(now.at(beside).is_some_and(|other| other != who && now.pieces[other].body.bursts));
        }
        now.pieces[who].cell = cell;
        ways.push((stands - 1. - NEARER * near(cell), cell, None));
        for to in now.targets(who) {
            if !now
                .hits(who, to)
                .iter()
                .any(|(cell, _)| now.at(*cell).is_some_and(|other| !now.pieces[other].is_solid()))
            {
                continue;
            }
            let mut after = now.clone();
            after.strike(who, to);
            let gain = before - worth(&after, DODGE) + own;
            if gain > 0.05 {
                // Whom others strike already is worth less, so that they do not all go for the weakest hero.
                let crowd = |cell: Cell| planned.iter().filter(|other| **other == cell).count().pow(2) as f64;
                let ours = |cell: Cell| now.at(cell).is_some_and(|other| now.pieces[other].side == Side::Us);
                let there = now.hits(who, to).into_iter().map(|(cell, _)| cell).filter(|cell| ours(*cell));
                let gain = gain - SPREAD * there.map(crowd).sum::<f64>();
                ways.push((stands + gain, cell, Some(way(cell, to))));
            }
        }
        now.pieces[who].cell = start;
    }
    ways.sort_by(|a, b| b.0.total_cmp(&a.0));
    ways.truncate(if random.chance(clever) { 1 } else { 5 });
    let Some((_, cell, plan)) = random.pick(&ways).copied() else { return };
    if cell != start {
        battle.pieces[who].walked = false;
        battle.walk(who, cell);
    }
    battle.pieces[who].plan = plan;
    if let Some(plan) = plan.filter(|plan| *plan != [0, 0]) {
        battle.pieces[who].looks = super::rules::straight(plan);
    }
    let looks = battle.pieces[who].looks;
    battle.told.push(super::rules::Event::Plans { who, plan, looks });
}

/// What one of ours does next: whether it walks, and where it strikes then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Advice {
    pub who: usize,
    pub walk: Option<Cell>,
    pub strike: Option<Cell>,
    pub gain: f64,
}

/// The best next thing for our side, or `None` if nothing is better than to end the round. With `random` it is one of
/// the best few, as somebody would play who does not see everything.
pub fn advise(battle: &Battle, few: usize, random: &mut Random) -> Option<Advice> {
    let mut now = battle.clone();
    now.told.clear();
    let exits = distances(&now, now.cells().filter(|cell| now.spot(*cell).exit).collect::<Vec<_>>().into_iter());
    let foes = distances(&now, now.side(Side::Them).map(|(_, piece)| piece.cell).collect::<Vec<_>>().into_iter());
    // The board after the dead have struck, and who is where.
    let judge = |mut after: Battle| {
        if after.won.is_none() {
            after.end_round();
        }
        let to = |map: &BTreeMap<Cell, i32>, cell: Cell| f64::from(map.get(&cell).copied().unwrap_or(30));
        let places: f64 = after.side(Side::Us).map(|(_, piece)| match &after.goal {
            Goal::Escort(name) if *name == piece.kind => -1.6 * to(&exits, piece.cell),
            Goal::Reach(_) => -1.1 * to(&exits, piece.cell),
            Goal::Hold | Goal::Protect(_) => -0.12 * to(&foes, piece.cell),
            // The rounds are counted, so whoever has to beat somebody has to go there.
            _ => -(0.1 + 0.5 * f64::from(after.round) / f64::from(after.rounds)) * to(&foes, piece.cell),
        } + 0.1 * f64::from(after.spot(piece.cell).height)).sum();
        worth(&after, 1.) + places
    };
    let idle = judge(now.clone());
    let mut ways: Vec<Advice> = Vec::new();
    for who in 0..now.pieces.len() {
        let one = &now.pieces[who];
        if one.side != Side::Us || !one.is_here() || one.struck {
            continue;
        }
        let mut places = vec![None];
        if !one.walked {
            places.extend(now.walks(who).into_iter().map(Some));
        }
        for walk in places {
            let mut there = now.clone();
            if walk.is_some_and(|to| !there.walk(who, to)) {
                continue;
            }
            let mut add_way =
                |after: Battle, strike| ways.push(Advice { who, walk, strike, gain: judge(after) - idle });
            if walk.is_some() {
                add_way(there.clone(), None);
            }
            if there.won.is_some() {
                continue;
            }
            for to in there.targets(who) {
                if there
                    .hits(who, to)
                    .iter()
                    .any(|(cell, _)| there.at(*cell).is_some_and(|other| !there.pieces[other].is_solid()))
                {
                    let mut after = there.clone();
                    after.strike(who, to);
                    add_way(after, Some(to));
                }
            }
        }
    }
    ways.retain(|way| way.gain > 0.01);
    ways.sort_by(|a, b| b.gain.total_cmp(&a.gain));
    ways.truncate(few.max(1));
    random.pick(&ways).copied()
}

/// All of the dead walk and plan, one after the other.
// ALONE #[cfg(test)]
pub fn think_all(battle: &mut Battle, clever: f64, random: &mut Random) {
    for who in 0..battle.pieces.len() {
        if battle.pieces[who].side == Side::Them {
            think(battle, who, clever, random);
        }
    }
}

/// A whole battle without a picture: ours do one of the best `few` things at a time. For bots, and to try a board.
// ALONE #[cfg(test)]
pub fn play_out(mut battle: Battle, clever: f64, few: usize, random: &mut Random) -> Battle {
    while battle.won.is_none() {
        think_all(&mut battle, clever, random);
        while let Some(next) = advise(&battle, few, random).filter(|_| battle.won.is_none()) {
            if let Some(to) = next.walk {
                battle.walk(next.who, to);
            }
            if let Some(to) = next.strike.filter(|_| battle.won.is_none()) {
                battle.strike(next.who, to);
            }
        }
        if battle.won.is_none() {
            battle.end_round();
        }
        battle.told.clear();
    }
    battle
}
