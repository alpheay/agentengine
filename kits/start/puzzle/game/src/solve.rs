//! Finds the shortest way through a level by trying everything, one step after the other. The hints of the game come
//! from here, and the tests prove with it that each level can be solved and say how hard it is.
use super::rules::{At, Now, Plan, Way, Who};
use std::collections::HashMap;

/// So many situations are looked at before it gives up. The largest level of this game has less than a tenth of them.
pub const MOST: usize = 600_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// The fewest steps to the end.
    Way(Vec<Way>),
    /// Something stands where it never comes away.
    Never,
    TooLarge,
}

/// The way from here to the end, and how many situations were looked at.
pub fn solve(plan: &Plan, from: &Now) -> (Answer, usize) {
    // Each situation as its number and its power, with the one before it and the step between them.
    let mut all = vec![(from.key(plan), from.power, 0, Way::Up)];
    // The most power that one was reached with. The first time is with the fewest steps. A later one counts only with
    // more in the battery.
    let mut known = HashMap::from([(from.key(plan), from.power)]);
    let (mut now, mut seen, mut next) = (from.clone(), Vec::new(), 0);
    while next < all.len() {
        let (key, power, ..) = all[next];
        now.set(key, power);
        if now.is_won(plan) {
            let mut way = Vec::new();
            while next != 0 {
                way.push(all[next].3);
                next = all[next].2;
            }
            way.reverse();
            return (Answer::Way(way), all.len());
        }
        if all.len() > MOST {
            return (Answer::TooLarge, all.len());
        }
        for way in Way::ALL {
            now.set(key, power);
            seen.clear();
            if !now.go(plan, way, &mut seen) || now.is_lost(plan) {
                continue;
            }
            let then = now.key(plan);
            let before = known.get(&then).copied();
            if before.is_none_or(|before| now.power > before) {
                known.insert(then, now.power);
                all.push((then, now.power, next, way));
            }
        }
        next += 1;
    }
    (Answer::Never, all.len())
}

/// The way of the robot to a cell while nothing else is pushed: for a click. Beside what stands there it stops, and
/// from there the last step pushes.
pub fn walk(plan: &Plan, from: &Now, to: At) -> Vec<Way> {
    let beside = |at: At| Way::ALL.into_iter().find(|way| plan.next(at, *way) == to);
    if let Some(way) = beside(from.robots[0]) {
        return vec![way];
    }
    let taken = plan.cells[usize::from(to)].solid || from.things.contains(&to);
    let mut all = vec![(from.clone(), Vec::new())];
    let (mut next, mut seen) = (0, Vec::new());
    while let Some((now, way)) = all.get(next).cloned() {
        let at = now.robots[0];
        if at == to || taken && beside(at).is_some() {
            return way;
        }
        for one in Way::ALL {
            let mut then = now.clone();
            seen.clear();
            let is_quiet =
                then.go(plan, one, &mut seen) && !seen.iter().any(|moved| matches!(moved.who, Who::Thing(_)));
            if is_quiet && !all.iter().any(|(known, _)| known.robots == then.robots && known.rugs == then.rugs) {
                all.push((then, [way.as_slice(), &[one]].concat()));
            }
        }
        next += 1;
    }
    Vec::new()
}
