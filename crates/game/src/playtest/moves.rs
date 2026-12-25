//! What the hands of a bot do for some ticks, and the same as steps of a script.
use crate::critic::alone::quoted;
use agentengine_core::Vec2;
use agentengine_ui::Act;
use std::fmt::Write;
use std::sync::Arc;

pub type Name = Arc<str>;

/// The hands of a player for some ticks. What is not in it is let go.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Move {
    pub axes: Vec<(Name, f64)>,
    /// Down for the whole time.
    pub held: Vec<Name>,
    /// Down for one tick.
    pub taps: Vec<Name>,
    /// Where the pointer goes, in pixels.
    pub point: Option<Vec2>,
    /// What is done to a widget before all of that.
    pub act: Option<(Name, Act)>,
    pub ticks: u32,
}

fn act_words(act: &Act) -> String {
    match act {
        Act::Set(value) => format!("set {value}"),
        Act::Type(text) => format!("type {text:?}"),
        Act::Submit => "submit".into(),
        Act::Scroll(lines) => format!("scroll {lines}"),
        _ => "click".into(),
    }
}

impl Move {
    pub fn wait(ticks: u32) -> Self {
        Self { ticks, ..Self::default() }
    }
    pub fn click(widget: &Name, ticks: u32) -> Self {
        Self { act: Some((widget.clone(), Act::Click)), ticks, ..Self::default() }
    }
    /// One more tick with the same hands.
    pub fn after(&self) -> Self {
        Self { axes: self.axes.clone(), held: self.held.clone(), ..Self::wait(1) }
    }
    /// Only to let time pass goes on with what the hands do already.
    fn goes_on(&self, hands: &Self) -> bool {
        self.taps.is_empty()
            && self.point.is_none()
            && self.act.is_none()
            && self.axes == hands.axes
            && self.held == hands.held
    }
}

/// The steps of a script that do the same, a line for each move.
pub fn script(moves: &[Move]) -> String {
    let (mut out, mut hands, mut waits) = (String::new(), Move::default(), 0);
    for one in moves {
        if one.goes_on(&hands) {
            waits += one.ticks;
            continue;
        }
        if waits > 0 {
            let _ = writeln!(out, "step {waits}");
        }
        let mut steps: Vec<String> = Vec::new();
        for (name, _) in hands.axes.iter().filter(|(name, _)| !one.axes.iter().any(|(own, _)| own == name)) {
            steps.push(format!("axis {} 0", quoted(name)));
        }
        steps.extend(hands.held.iter().filter(|name| !one.held.contains(name)).map(|name| format!("release {name}")));
        if let Some((path, act)) = &one.act {
            steps.push(format!("act {} {}", quoted(path), act_words(act)));
        }
        if let Some(at) = one.point {
            steps.push(format!("input pointer {} {}", at.x, at.y));
        }
        for (name, value) in one.axes.iter().filter(|axis| !hands.axes.contains(axis)) {
            steps.push(format!("axis {} {value}", quoted(name)));
        }
        steps.extend(one.held.iter().filter(|name| !hands.held.contains(name)).map(|name| format!("hold {name}")));
        // `press` lets a tick pass, and all of these are down in the same one.
        if let Some((last, more)) = one.taps.split_last() {
            steps.extend(more.iter().map(|name| format!("hold {name}")));
            steps.push(format!("press {last}"));
            steps.extend(more.iter().map(|name| format!("release {name}")));
        }
        if !steps.is_empty() {
            let _ = write!(out, "{}; ", steps.join("; "));
        }
        waits = one.ticks.max(1) - u32::from(!one.taps.is_empty());
        hands = Move { axes: one.axes.clone(), held: one.held.clone(), ..Move::default() };
    }
    if waits > 0 {
        let _ = writeln!(out, "step {waits}");
    }
    out
}

#[test]
fn moves_are_steps_of_a_script() {
    let walk = Move { axes: vec![("walk".into(), 1.)], ticks: 10, ..Move::default() };
    let moves = [
        Move::click(&"title/play".into(), 1),
        walk.clone(),
        walk.clone(),
        Move { taps: vec!["jump".into()], held: vec!["mouse left".into()], ..walk.clone() },
        Move { point: Some(Vec2::new(3., 4.5)), axes: vec![("pad left x".into(), -0.5)], ..Move::wait(2) },
        // Two keys go down in the same tick.
        Move { taps: vec!["jump".into(), "strike".into()], ..Move::wait(3) },
    ];
    // `press` takes one of the ticks.
    let expected = "act title/play click; step 1\naxis walk 1; step 20\nhold mouse left; press jump; step 9\n\
                    axis walk 0; release mouse left; input pointer 3 4.5; axis \"pad left x\" -0.5; step 2\n\
                    axis \"pad left x\" 0; hold jump; press strike; release jump; step 2\n";
    assert_eq!(script(&moves), expected);
}
