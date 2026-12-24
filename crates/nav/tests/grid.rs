//! Grids against known answers, and against searches so simple that they cannot be wrong.
use agentengine_core::{Vec2, Vec2i};
use agentengine_nav::*;
use agentengine_reflect::{load, save, state_hash, write};
use agentengine_world::Random;
use std::collections::{BTreeMap, BTreeSet};

fn at(x: i32, y: i32) -> Vec2i {
    Vec2i::new(x, y)
}
fn steps(neighbours: Neighbours) -> Vec<(Vec2i, f64)> {
    let all = (-1..=1).flat_map(|y| (-1..=1).map(move |x| at(x, y))).filter(|step| *step != Vec2i::ZERO);
    let cost = |step: Vec2i| match (step.x * step.y != 0, neighbours) {
        (false, _) | (true, Neighbours::EightEqual) => Some((step, 1.)),
        (true, Neighbours::Eight) => Some((step, 99. / 70.)),
        (true, Neighbours::Four) => None,
    };
    all.filter_map(cost).collect()
}

/// Relax every edge until nothing changes any more.
fn slow_distances(grid: &Grid, from: Vec2i) -> BTreeMap<Vec2i, f64> {
    let mut far = BTreeMap::from([(from, 0.)]);
    let mut open = BTreeSet::from([from]);
    while let Some(cell) = open.pop_first() {
        for (step, length) in steps(grid.neighbours()) {
            let (next, beside) = (cell + step, [at(step.x, 0), at(0, step.y)].map(|side| cell + side));
            if grid.is_free(next) && beside.iter().all(|side| grid.is_free(*side)) {
                let reached = far[&cell] + length * f64::from(grid.cost(next));
                if far.get(&next).is_none_or(|old| reached < old - 1e-9) {
                    far.insert(next, reached);
                    open.insert(next);
                }
            }
        }
    }
    far
}

/// What a path costs. Panics if a step is not allowed.
fn cost(grid: &Grid, path: &[Vec2i]) -> f64 {
    let step = |pair: &[Vec2i]| {
        let step = pair[1] - pair[0];
        assert!([pair[1], pair[0] + at(step.x, 0), pair[0] + at(0, step.y)].iter().all(|c| grid.is_free(*c)));
        let known = steps(grid.neighbours()).into_iter().find(|(known, _)| *known == step);
        known.expect("a step to a neighbour").1 * f64::from(grid.cost(pair[1]))
    };
    path.windows(2).map(step).sum()
}

fn random_grid(random: &mut Random, rough: bool) -> Grid {
    let (width, height) = (random.whole(1, 24) as i32, random.whole(1, 24) as i32);
    let mut grid = Grid::new(width, height);
    let blocked = random.range(0., 0.45);
    for cell in grid.cells() {
        if random.chance(blocked) {
            grid.block(cell);
        } else if rough && random.chance(0.4) {
            grid.set_cost(cell, random.whole(1, 9) as u8);
        }
    }
    let neighbours = [Neighbours::Four, Neighbours::Eight, Neighbours::EightEqual];
    grid.with_neighbours(*random.pick(&neighbours).unwrap())
}

#[test]
fn every_search_finds_what_a_slow_one_finds() {
    let mut random = Random::new(1);
    for round in 0..1500 {
        let grid = random_grid(&mut random, round % 2 == 0);
        let cells: Vec<_> = grid.cells().collect();
        let (from, to) = (*random.pick(&cells).unwrap(), *random.pick(&cells).unwrap());
        if !grid.is_free(from) {
            assert_eq!(grid.path(from, to), Err(NoPath::NoStart));
            continue;
        }
        let slow = slow_distances(&grid, from);
        let show = || format!("round {round}, {from:?} to {to:?}, {:?}\n{}", grid.neighbours(), grid.rows().join("\n"));
        match grid.path(from, to) {
            Ok(path) => {
                assert_eq!((path[0], path[path.len() - 1]), (from, to), "{}", show());
                assert!((cost(&grid, &path) - slow[&to]).abs() < 1e-6, "{} {}", cost(&grid, &path), show());
                // Smooth paths see from corner to corner.
                let smooth = grid.smooth(&path);
                assert_eq!((smooth[0], smooth[smooth.len() - 1]), (from, to));
                let seen = |pair: &[Vec2i]| pair[0] == pair[1] || grid.line_of_sight(pair[0], pair[1]);
                assert!(smooth.windows(2).all(seen), "{smooth:?} {}", show());
            }
            Err(why) => {
                assert!(!slow.contains_key(&to), "{}", show());
                assert_eq!(why, if grid.is_free(to) { NoPath::Islands } else { NoPath::NoGoal });
            }
        }
        // Distances with a limit, and flows from everywhere.
        let limit = random.range(0., 30.) as f32;
        let range = grid.distances(from, limit);
        let flow = grid.flow(&[to]);
        for cell in grid.cells() {
            let near = slow.get(&cell).filter(|far| **far <= f64::from(limit) + 1e-4);
            assert_eq!(range.moves(cell).is_some(), near.is_some(), "{cell:?} {limit} {}", show());
            if let Some(near) = near {
                assert!((f64::from(range.moves(cell).unwrap()) - near).abs() < 1e-3);
                assert!((cost(&grid, &range.path(cell)) - near).abs() < 1e-3);
            }
        }
        if let Some(slow) = slow.get(&to) {
            assert!((f64::from(flow.moves(from).unwrap()) - slow).abs() < 1e-2, "{}", show());
            assert!((cost(&grid, &flow.path(from)) - slow).abs() < 1e-2);
        }
    }
}

#[test]
fn a_changed_grid_is_like_a_new_one() {
    let mut random = Random::new(2);
    for _ in 0..60 {
        let mut grid = random_grid(&mut random, true).with_radius(random.range(0.1, 2.) as f32);
        let cells: Vec<_> = grid.cells().collect();
        for _ in 0..40 {
            let (from, to) = (*random.pick(&cells).unwrap(), *random.pick(&cells).unwrap());
            grid.set_cost(*random.pick(&cells).unwrap(), random.whole(-3, 3).max(0) as u8);
            let new = Grid::from_rows(&grid.rows()).unwrap().with_neighbours(grid.neighbours());
            let new = new.with_radius(grid.radius());
            assert_eq!(grid.is_reachable(from, to), new.is_reachable(from, to), "\n{}", grid.rows().join("\n"));
            assert_eq!(grid.path(from, to), new.path(from, to));
        }
    }
}

#[test]
fn mazes_have_one_way() {
    let grid = Grid::parse(
        "
        .#.....
        .#.###.
        .#...#.
        .###.#.
        .....#.
        ",
    )
    .unwrap();
    let path = grid.path(at(0, 4), at(6, 0)).unwrap();
    assert_eq!(path.len(), 23);
    // Along the walls it is straight, so only the corners are left.
    assert_eq!(grid.smooth(&path).len(), 8);
    assert_eq!(grid.path(at(0, 4), at(1, 4)), Err(NoPath::NoGoal));
    assert_eq!(grid.path(at(-1, 4), at(1, 4)), Err(NoPath::NoStart));
}

#[test]
fn a_diagonal_step_never_cuts_a_corner() {
    let grid = Grid::parse(".#\n..").unwrap();
    assert_eq!(grid.path(at(0, 1), at(1, 0)).unwrap(), [at(0, 1), at(0, 0), at(1, 0)]);
    let closed = Grid::parse(".#\n#.").unwrap();
    assert_eq!(closed.path(at(0, 1), at(1, 0)), Err(NoPath::Islands));
}

#[test]
fn a_smooth_path_does_not_go_through_mud() {
    let grid = Grid::parse(
        "
        .......
        ..999..
        ..999..
        .......
        ",
    )
    .unwrap();
    let path = grid.path(at(0, 1), at(6, 2)).unwrap();
    let smooth = grid.smooth(&path);
    assert!(smooth.len() > 2 && smooth.iter().all(|cell| grid.cost(*cell) == 1), "{smooth:?}");
    // Without a detour the mud has to be crossed.
    let narrow = Grid::parse(".9.").unwrap();
    assert_eq!(narrow.smooth(&narrow.path(at(0, 0), at(2, 0)).unwrap()), [at(0, 0), at(2, 0)]);
}

#[test]
fn a_wide_walker_needs_a_wide_gap() {
    let text = "
        .........
        .........
        .........
        ####.####
        .........
        .........
        .........
        ";
    let (from, to) = (at(4, 1), at(4, 5));
    let grid = Grid::parse(text).unwrap();
    assert!(grid.path(from, to).is_ok());
    let mut wide = Grid::parse(text).unwrap().with_radius(1.5);
    assert_eq!(wide.path(from, to), Err(NoPath::TooNarrow));
    wide.open(at(3, 3));
    assert_eq!(wide.path(from, to), Err(NoPath::TooNarrow));
    // A gap exactly as wide as the walker is enough.
    wide.open(at(5, 3));
    assert_eq!(wide.path(from, to).unwrap(), [at(4, 1), at(4, 2), at(4, 3), at(4, 4), at(4, 5)]);
    wide.block(at(4, 3));
    assert_eq!(wide.path(from, to), Err(NoPath::TooNarrow));
    wide.block(at(3, 3));
    wide.block(at(5, 3));
    assert_eq!(wide.path(from, to), Err(NoPath::Islands));
}

#[test]
fn cells_have_places() {
    let grid = Grid::new(4, 3).with_cell_size(2.).with_origin(Vec2::new(-4., 10.));
    assert_eq!(grid.cell_at(Vec2::new(-3.9, 15.9)), at(0, 2));
    assert_eq!(grid.cell_at(Vec2::new(-4.1, 9.9)), at(-1, -1));
    assert_eq!(grid.center(at(3, 0)), Vec2::new(3., 11.));
    let mut random = Random::new(1);
    let near = grid.random_cell(at(0, 0), 2.1, &mut random).unwrap();
    assert!([at(0, 0), at(1, 0), at(0, 1)].contains(&near));
}

#[test]
fn a_flow_leads_around_walls() {
    let grid = Grid::parse(".#.\n.#.\n...").unwrap();
    let flow = grid.flow(&[at(2, 2)]);
    let mut point = Vec2::new(0.5, 2.5);
    for _ in 0..100 {
        point += flow.direction(point) * 0.1;
    }
    assert!(point.distance_to(Vec2::new(2.5, 2.5)) < 0.6, "{point:?}");
    assert_eq!(flow.direction(Vec2::new(1.5, 2.5)), Vec2::ZERO);
}

#[test]
fn a_grid_is_text_for_agents_and_exact_in_a_save() {
    let mut grid = Grid::parse("#.2\nz9.").unwrap().with_cell_size(0.1).with_origin(Vec2::new(0.3, 0.7));
    grid.block(at(2, 0));
    assert_eq!(grid.rows(), ["#.2", "z9#"]);
    let again = load::<Grid>(&save(&grid)).unwrap().0;
    assert_eq!(again, grid);
    assert_eq!(state_hash(&again), state_hash(&grid));
    write(&mut grid, "rows/0", "\"...\"").unwrap();
    assert_eq!((grid.cost(at(0, 1)), grid.version()), (1, 2));
    assert_ne!(state_hash(&again), state_hash(&grid));
    assert!(write(&mut grid, "rows/0", "\"..\"").unwrap_err().fix.contains("equally long"));
    assert!(write(&mut grid, "rows/1", "\".!.\"").unwrap_err().cause.contains("row 2 column 2"));
    assert!(write(&mut grid, "cell_size", "0").is_err());
    assert!(Grid::parse("").is_err());
}

#[test]
fn all_costs_at_once_are_the_same_as_one_after_the_other() {
    let mut costs = vec![1; 40 * 30];
    let mut grid = Grid::new(40, 30).with_radius(1.2);
    let empty = grid.version();
    assert!(!grid.set_costs(&costs) && grid.version() == empty);
    // Few and many, which go two ways.
    for wall in [vec![45, 46], (400..700).collect::<Vec<usize>>()] {
        let mut slow = grid.clone();
        for index in wall {
            costs[index] = 0;
            slow.block(Vec2i::new(index as i32 % 40, index as i32 / 40));
        }
        let before = grid.version();
        assert!(grid.set_costs(&costs) && grid.version() > before);
        assert_eq!(grid.rows(), slow.rows());
        assert!(grid.cells().all(|cell| grid.is_free(cell) == slow.is_free(cell)));
    }
    let next = Grid::new(40, 30).after(&grid);
    assert!(next.version() > grid.version());
}
