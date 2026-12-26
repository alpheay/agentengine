//! The report for somebody who reads it, and for a program.
use super::twin::{INPUTS, line};
use super::{Input, Trace, Verdict};
use agentengine_reflect::{Change, Value, json};
use std::fmt::{self, Display, Formatter};

/// So many lines at most. `--json` has everything.
const LINES: usize = 30;
/// So many parts of the state, and so many events, are read at a glance.
const CHANGES: usize = 4;
const LEFT: usize = 3;
const EVENTS: usize = 5;
/// So many for a program. A key that opens a level changes thousands.
const PARTS: usize = 40;

impl Display for Verdict {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Works { ticks: 1 } => write!(f, "works after 1 tick"),
            Self::Works { ticks } => write!(f, "works after {ticks} ticks"),
            Self::Eaten { by } => write!(f, "eaten by {by}"),
            Self::Disabled { by } => write!(f, "{by} is disabled, so nothing comes of it"),
            Self::Unbound => write!(f, "no action has this key"),
            Self::NeverAsked => write!(f, "the game never asked for it"),
            Self::DownAlready => {
                write!(f, "it was down already, and a press is only the moment in which it goes down: release it first")
            }
            Self::DeadZone { moved, dead } => write!(f, "{moved} is within the dead zone of {dead}"),
            Self::NoCommand => write!(f, "the game asked for it, and sent no command"),
            Self::Refused { why } => write!(f, "refused: {why}"),
            Self::NothingChanged => write!(f, "command sent, nothing changed"),
            Self::OnlyNoted { paths, ticks } => {
                let many = if *ticks == 1 { "tick" } else { "ticks" };
                write!(f, "command sent, only {} changed for {ticks} {many}, and nothing came of it", paths.join(", "))
            }
            Self::Stopped { why } => write!(f, "the game stopped because of it: {why}"),
            Self::Played => write!(f, "a recording gives the commands, and nobody else"),
            Self::NotLookedAt => write!(f, "not looked at, only the last {INPUTS} are: trace fewer ticks"),
        }
    }
}

fn change(change: &Change) -> String {
    let Change { path, before, after } = change;
    match (before, after) {
        (Value::Null, Value::Object(_) | Value::Array(_)) => format!("+ {path}"),
        (Value::Null, value) => format!("+ {path} {}", line(value)),
        (_, Value::Null) => format!("- {path}"),
        _ => format!("{path} {} -> {}", line(before), line(after)),
    }
}
fn list(all: &[String], most: usize) -> String {
    let more = if all.len() > most { format!("; {} more", all.len() - most) } else { String::new() };
    all[..all.len().min(most)].join("; ") + &more
}

impl Input {
    /// `never asked for "jump"` says more than `it`.
    fn told(&self) -> String {
        match &self.verdict {
            Verdict::NeverAsked => {
                let names = if self.bound.is_empty() { std::slice::from_ref(&self.name) } else { &self.bound[..] };
                let names: Vec<String> = names.iter().map(|name| format!("{name:?}")).collect();
                format!("the game never asked for {}", names.join(" or "))
            }
            verdict => verdict.to_string(),
        }
    }
    /// From the key to where its way ends.
    fn chain(&self) -> String {
        let mut parts = Vec::new();
        if let Some((by, why)) = &self.taken {
            parts.push(format!("taken by {by} ({why})"));
        } else if self.name.starts_with("send ") {
            parts.push("sent from outside".into());
        } else {
            let is_own = |name: &String| self.name.split(' ').any(|word| word == name);
            if self.bound.iter().any(is_own) {
                parts.push("by its name".into());
            } else {
                parts.push("free".into());
                parts.extend((!self.bound.is_empty()).then(|| self.bound.join(", ")));
            }
            parts.extend((!self.asked.is_empty()).then(|| "asked for".into()));
        }
        if !self.commands.is_empty() {
            let commands: Vec<String> = self.commands.iter().map(|(_, command)| command.clone()).collect();
            parts.push(format!("command {}", list(&commands, 3)));
        }
        parts.join(" -> ")
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("{}, tick {}: {}", self.name, self.tick, self.chain())];
        let first = !self.changed.is_empty();
        let events: Vec<String> = self.events.iter().map(|(tick, event)| format!("{event} ({tick})")).collect();
        if first && !matches!(self.verdict, Verdict::OnlyNoted { .. }) {
            let all: Vec<String> = self.changed.iter().map(change).collect();
            lines.push(format!("  tick {}: {}", self.when, list(&all, CHANGES)));
        }
        if !events.is_empty() {
            lines.push(format!("  then: {}", list(&events, EVENTS)));
        }
        if first && self.until > self.when {
            let [first, last] = self.loose;
            // The camera counts when it is all that the input has moved.
            let loose = if first == self.changed.len() { 0 } else { last };
            let all: Vec<String> = self.left[..self.left.len() - loose].iter().map(change).collect();
            if self.left == self.changed {
                lines.push(format!("  tick {}: still so", self.until));
            } else if all.is_empty() && self.verdict.is_good() {
                let but = if loose > 0 { ", but for the camera, dust or an animation" } else { "" };
                lines.push(format!("  tick {}: all is again as without it{but}", self.until));
            } else if !all.is_empty() {
                lines.push(format!("  tick {}: {}", self.until, list(&all, LEFT)));
            }
        }
        lines.push(format!("  {}", self.told()));
        lines.extend(self.hints.iter().map(|hint| format!("    {hint}")));
        lines
    }
}

impl Display for Trace {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mut end: Vec<String> = self.notes.iter().map(|note| format!("note: {note}")).collect();
        let [from, to] = self.ticks;
        let changed = self.inputs.iter().any(|input| !input.changed.is_empty());
        let arrow = if changed { "; A -> B is without the input -> with it" } else { "" };
        let time = self.time.map_or_else(String::new, |(usual, slowest, tick)| {
            format!(", {usual:.2} ms each, the slowest {slowest:.2} ms (tick {tick})")
        });
        end.push(format!("ticks {from}..{to}{time}{arrow}"));
        // The same key again needs no lines of its own if the same came of it. The camera may differ.
        let paths = |input: &Input| -> Vec<String> {
            let count = input.changed.len() - input.loose[0];
            input.changed[..count].iter().map(|change| change.path.clone()).collect()
        };
        let events = |input: &Input| -> Vec<String> { input.events.iter().map(|(_, event)| event.clone()).collect() };
        let mut groups: Vec<(&Input, Vec<u64>)> = Vec::new();
        for input in &self.inputs {
            let is_same = |other: &Input| {
                other.name == input.name
                    && other.told() == input.told()
                    && other.commands.len() == input.commands.len()
                    && paths(other) == paths(input)
                    && events(other) == events(input)
            };
            match groups.iter_mut().find(|(other, _)| is_same(other)) {
                Some((_, ticks)) => ticks.push(input.tick),
                None => groups.push((input, Vec::new())),
            }
        }
        // What did not work is what somebody asks about, so it keeps its lines longest.
        let mut blocks: Vec<Vec<String>> = groups.iter().map(|(input, _)| input.lines()).collect();
        for (block, (_, again)) in blocks.iter_mut().zip(&groups) {
            if !again.is_empty() {
                let ticks: Vec<String> = again.iter().take(8).map(u64::to_string).collect();
                let more = if again.len() > 8 { format!(" and {} times more", again.len() - 8) } else { String::new() };
                block.push(format!("    the same in tick {}{more}", ticks.join(", ")));
            }
        }
        let room = LINES.saturating_sub(end.len());
        let count = |blocks: &[Vec<String>]| blocks.iter().map(Vec::len).sum::<usize>();
        for good in [true, false] {
            for (i, (input, _)) in groups.iter().enumerate().rev() {
                if count(&blocks) > room && input.verdict.is_good() == good && blocks[i].len() > 1 {
                    blocks[i] = vec![format!("{}, tick {}: {}", input.name, input.tick, input.told())];
                }
            }
        }
        let mut lines: Vec<String> = blocks.into_iter().flatten().collect();
        if lines.len() > room {
            let left = lines.len() + 1 - room;
            lines.truncate(room - 1);
            lines.push(format!("{left} lines more: `--json` has everything"));
        }
        lines.extend(end);
        write!(f, "{}", lines.join("\n"))
    }
}

impl Trace {
    pub(crate) fn to_value(&self) -> Value {
        let changes = |all: &[Change]| -> Value {
            all.iter()
                .take(PARTS)
                .map(|one| json!({"path": one.path, "without": one.before, "with": one.after}))
                .collect::<Vec<_>>()
                .into()
        };
        let input = |one: &Input| {
            json!({
                "name": one.name,
                "tick": one.tick,
                "verdict": one.verdict.name(),
                "text": one.told(),
                "works_after": match one.verdict { Verdict::Works { ticks } => Some(ticks), _ => None },
                "taken": one.taken.as_ref().map(|(by, why)| json!({"by": by, "why": why})),
                "bound": one.bound,
                "asked": one.asked,
                "commands": one.commands,
                "refused": one.refused.iter().map(|(what, why)| json!({"what": what, "why": why})).collect::<Vec<_>>(),
                "changed": changes(&one.changed),
                "changed_count": one.changed.len(),
                "left": changes(&one.left),
                "left_count": one.left.len(),
                "until": one.until,
                "events": one.events,
                "hints": one.hints,
            })
        };
        json!({
            "ticks": self.ticks,
            "inputs": self.inputs.iter().map(input).collect::<Vec<_>>(),
            "notes": self.notes,
            "tick_ms": self.time.map(|(usual, slowest, tick)| json!({"usual": usual, "slowest": slowest, "tick": tick})),
        })
    }
}
