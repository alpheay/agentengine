//! Why somebody cannot strike or walk there, in one short text for each reason. Whoever looks at a cell on which a click
//! does nothing reads it below the board. It asks the rules and changes nothing, so it can go along into any other game.
use super::rules::{Aim, Battle, Ground, add, straight, way};
use crate::kit::grid::Cell;

/// Numbers are places in `pieces`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// It has done it already.
    Done,
    Near,
    Far,
    /// It strikes to its four sides only.
    Corner,
    /// Not in a line with it.
    Aside,
    /// The ground there is higher than it can reach, or lower.
    High,
    Low,
    /// The ground between is higher.
    Hill,
    /// Somebody is in the way of the shot.
    Between(usize),
    /// So many steps, if it had them.
    Steps(usize),
    /// Somebody stands there.
    Taken(usize),
    /// Others stand around it on every way.
    Closed,
    /// A step of two on every way.
    Steep,
    Water,
    Lava,
    Nothing,
}

/// Why it cannot strike this cell from where it stands. `None`: it can.
pub fn not_strike(battle: &Battle, who: usize, to: Cell) -> Option<No> {
    let one = &battle.pieces[who];
    if one.struck {
        return Some(No::Done);
    }
    let around = one.strike.aim == Aim::Around;
    if battle.targets(who).contains(&to) || around && battle.hits(who, one.cell).iter().any(|(cell, _)| *cell == to) {
        return None;
    }
    let ([x, y], [near, far]) = (way(one.cell, to).map(i32::abs), one.strike.far);
    let height = |cell| battle.spot(cell).height - battle.spot(one.cell).height;
    Some(match one.strike.aim {
        Aim::Beside if x == 1 && y == 1 => No::Corner,
        Aim::Beside if x + y == 1 => {
            if height(to) > 0 {
                No::High
            } else {
                No::Low
            }
        }
        Aim::Line if x > 0 && y > 0 => No::Aside,
        Aim::Line if x + y <= far => {
            // The first thing on the way that stops the shot.
            let ahead = straight(way(one.cell, to));
            let cells = std::iter::successors(Some(add(one.cell, ahead)), |cell| Some(add(*cell, ahead)));
            let stops = |cell: Cell| match battle.at(cell) {
                _ if height(cell) > 0 => Some(if cell == to { No::High } else { No::Hill }),
                Some(other) if cell != to => Some(No::Between(other)),
                _ => None,
            };
            cells.take(far.max(0) as usize).find_map(stops).unwrap_or(No::Far)
        }
        _ if x + y < near => No::Near,
        _ => No::Far,
    })
}

/// Why it cannot walk to this cell. `None`: it can, or stands there.
pub fn not_walk(battle: &Battle, who: usize, to: Cell) -> Option<No> {
    let one = &battle.pieces[who];
    if to == one.cell || !one.walked && battle.path(who, to).is_some() {
        return None;
    }
    Some(match (battle.spot(to).ground, battle.at(to)) {
        (Ground::Water, _) => No::Water,
        (Ground::Lava, _) => No::Lava,
        (Ground::Nothing, _) => No::Nothing,
        _ if one.walked => No::Done,
        (_, Some(other)) => No::Taken(other),
        _ => match (battle.steps_to(who, to, false), battle.steps_to(who, to, true)) {
            (Some(steps), _) => No::Steps(steps),
            (None, Some(_)) => No::Closed,
            (None, None) => No::Steep,
        },
    })
}

impl No {
    /// The whole sentence. `one` is who cannot, `it` is who or what is there, and `name` knows the others.
    pub fn strike(self, one: &str, it: &str, name: impl Fn(usize) -> String) -> String {
        let far = match self {
            Self::Done => return format!("{one} has struck in this round"),
            Self::Between(other) => return format!("{} is in between", name(other)),
            Self::Hill => return "The ground in between is too high".into(),
            Self::Near => "too near",
            Self::Corner => "across a corner",
            Self::Aside => "not in a straight line",
            Self::High => "too high up",
            Self::Low => "too far below",
            _ => "too far away",
        };
        format!("{it} is {far}")
    }
    /// `steps` is how far it can go in a round.
    pub fn walk(self, one: &str, steps: i32, name: impl Fn(usize) -> String) -> String {
        match self {
            Self::Done => format!("{one} has walked in this round"),
            Self::Steps(far) => format!("Too far: {far} steps, and {one} has {steps}"),
            Self::Taken(other) => format!("{} stands there", name(other)),
            Self::Closed => "Somebody stands in the way".into(),
            Self::Steep => "Too steep: one step can be climbed, two cannot".into(),
            Self::Water => "Nobody walks on water".into(),
            Self::Lava => "Nobody walks on lava".into(),
            _ => "There is nothing to stand on".into(),
        }
    }
}
