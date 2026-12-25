//! A part of the road, and gone with it. A battle by a formula: the same number gives the same board, the same foes and the same company, for everybody.
use super::files::{Arrive, Field, Kind, Level};
use super::mind;
use super::road::Gift;
use super::rules::{Battle, Goal, Side};
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

const WIDE: i32 = 8;

/// The board, the company, and its gifts. Of some boards it takes the first that a middling player wins, but not at once.
pub fn battle(seed: u64, world: &World, level: &Level) -> Result<(Field, Vec<String>, Vec<String>)> {
    let kinds = super::files::kinds(world);
    let mut best = None;
    for turn in 0..24 {
        let mut random = Random::new(seed.wrapping_mul(1000) + turn);
        let field = board(&mut random, &kinds);
        let mut team: Vec<String> =
            kinds.iter().filter(|(_, kind)| kind.is_hero()).map(|(name, _)| name.clone()).collect();
        random.shuffle(&mut team);
        team.truncate(4);
        let mut gifts: Vec<String> = world
            .files::<Gift>()
            .iter()
            .filter(|(_, gift)| team.contains(&gift.who))
            .map(|(name, _)| name.to_string())
            .collect();
        random.shuffle(&mut gifts);
        gifts.truncate(3);
        let company = super::road::company(world, &team, &gifts);
        let fair = (0..3).filter(|try_| {
            let start = Battle::new(&field, &company, &kinds, level);
            start.is_ok_and(|start| {
                let end = mind::play_out(start, level.clever, 2, &mut Random::new(*try_));
                end.won == Some(true) && end.round >= 3
            })
        });
        let fair = fair.count();
        best = Some((field, team, gifts));
        if fair >= 2 {
            break;
        }
    }
    best.ok_or_else(|| Fault::new("no board could be made").fix("look at the kinds in assets/kinds"))
}

fn board(random: &mut Random, kinds: &BTreeMap<String, Kind>) -> Field {
    let (lights, below) = (["golden", "noon", "overcast", "sunset", "day"], ["sea", "clouds"]);
    let look = random.whole(0, 2);
    let main = ['.', 's', '*'][look as usize];
    let count = (WIDE * WIDE) as usize;
    let at = |x: i32, y: i32| (y * WIDE + x) as usize;
    let (mut ground, mut heights, mut things) = (vec![main; count], vec![0; count], vec!['.'; count]);
    // Two hills, one for each side.
    for (from, to) in [(0, 3), (4, 7)] {
        let hill = [random.whole(0, 7) as i32, random.whole(from, to) as i32];
        let size = random.range(2.2, 3.4);
        for y in 0..WIDE {
            for x in 0..WIDE {
                let far = f64::from((x - hill[0]).pow(2) + (y - hill[1]).pow(2)).sqrt();
                heights[at(x, y)] = heights[at(x, y)].max((size - far).ceil().clamp(0., 2.) as i32);
            }
        }
    }
    // A brook across, with two or three ways over it.
    if random.chance(0.6) {
        let mut y = random.whole(3, 4) as i32;
        let mut fords: Vec<i32> = (0..WIDE).collect();
        random.shuffle(&mut fords);
        for x in 0..WIDE {
            (ground[at(x, y)], heights[at(x, y)]) = (if fords[..3].contains(&x) { '_' } else { '~' }, 0);
            if random.chance(0.25) && !fords[..3].contains(&x) {
                y = (y + 1).min(4);
                (ground[at(x, y)], heights[at(x, y)]) = ('~', 0);
            }
        }
    }
    for one in ground.iter_mut().filter(|one| **one == main) {
        if random.chance(0.22) {
            *one = *random.pick(&[',', ':', '/', '/']).unwrap_or(&',');
        }
    }
    for cell in 0..count {
        let (x, y) = (cell as i32 % WIDE, cell as i32 / WIDE);
        if (x == 0 || x == WIDE - 1) && (y == 0 || y == WIDE - 1) && random.chance(0.6) {
            (ground[cell], heights[cell]) = ('-', 0);
        }
    }
    // Where something can stand, by the row.
    let mut put = |letter: char, rows: std::ops::RangeInclusive<i32>, things: &mut Vec<char>| {
        let free: Vec<usize> = (0..count)
            .filter(|cell| {
                rows.contains(&(*cell as i32 / WIDE)) && things[*cell] == '.' && !"~-_".contains(ground[*cell])
            })
            .collect();
        if let Some(cell) = random.pick(&free) {
            things[*cell] = letter;
        }
    };
    for letter in ['1', '2', '3', '4'] {
        put(letter, 6..=7, &mut things);
    }
    for letter in ['l', 'l', 'l'] {
        put(letter, 3..=6, &mut things);
    }
    for letter in ['A', 'B'] {
        put(letter, 0..=3, &mut things);
    }
    for letter in ['t', 't', '#', 'r', 'o', 'o'] {
        put(letter, 1..=5, &mut things);
    }
    // What the dead may cost together.
    let foes: Vec<(&String, &Kind)> = kinds
        .iter()
        .filter(|(_, kind)| kind.side == Side::Them && !kind.body.heavy && !kind.letter.is_empty())
        .collect();
    let mut arrive = Vec::new();
    for number in 0..7 {
        let Some((name, kind)) = random.pick(&foes) else { break };
        if number < 4 {
            let free: Vec<usize> =
                (0..count / 8 * 3).filter(|cell| things[*cell] == '.' && !"~-_".contains(ground[*cell])).collect();
            if let Some(cell) = random.pick(&free) {
                things[*cell] = kind.letter.chars().next().unwrap_or('b');
            }
        } else {
            arrive.push(Arrive {
                round: number - 2,
                at: if number % 2 == 0 { "A" } else { "B" }.into(),
                who: name.to_string(),
            });
        }
    }
    let map = |cells: Vec<char>| -> String {
        cells.chunks(WIDE as usize).map(|row| row.iter().collect::<String>() + "\n").collect()
    };
    let hold = random.chance(0.35);
    Field {
        light: random.pick(&lights).unwrap_or(&"noon").to_string(),
        below: random.pick(&below).unwrap_or(&"sea").to_string(),
        sounds: ["meadow", "sea", "wind"][look as usize].into(),
        music: if random.chance(0.5) { "fight" } else { "fight-dark" }.into(),
        goal: if hold { Goal::Hold } else { Goal::Defeat },
        rounds: if hold { 5 } else { 8 },
        ground: map(ground),
        heights: map(heights.into_iter().map(|height| char::from_digit(height as u32, 10).unwrap_or('0')).collect()),
        things: map(things),
        arrive,
        ..Field::default()
    }
}
