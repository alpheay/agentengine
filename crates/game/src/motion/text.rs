//! The report for somebody who reads it, and for a program.
use super::{About, Motion};
use crate::inspect::round;
use agentengine_core::Tick;
use agentengine_reflect::{Value, json};
use std::fmt::{self, Display, Formatter};

const ROWS: usize = 6;
const COLUMNS: usize = 44;

/// A curve in letters, each row with its height.
fn plot(curve: &[f64], unit: &str) -> Vec<String> {
    let top = curve.iter().copied().fold(0., f64::max).max(1e-9);
    let columns = curve.len().min(COLUMNS);
    let at = |column: usize| curve[column * (curve.len() - 1) / (columns - 1).max(1)];
    let row = |value: f64| ((value / top).clamp(0., 1.) * (ROWS - 1) as f64).round() as usize;
    let line = |r: usize| {
        let cells: String = (0..columns).map(|c| if row(at(c)) == r { '*' } else { ' ' }).collect();
        let height = top * r as f64 / (ROWS - 1) as f64;
        format!("{height:6.2} {unit} |{}", cells.trim_end())
    };
    let mut lines: Vec<String> = (0..ROWS).rev().map(line).collect();
    let end = format!("{:.2} s", (curve.len() - 1) as f64 * Tick::DT);
    let pad = " ".repeat(8 + unit.len());
    lines.push(format!("{pad}0{}{end}", " ".repeat(columns.saturating_sub(end.len()).max(1))));
    lines
}

impl Motion {
    /// What is said about a part when nothing is wrong with it. Empty when it did not happen.
    fn fine(&self, about: About) -> Vec<String> {
        match about {
            About::Camera => {
                let Some(camera) = &self.camera else { return Vec::new() };
                let mut text = match (&camera.follows, camera.way < 1.) {
                    (_, true) => "it stands still".to_owned(),
                    // On stairs, for example, while the camera goes evenly.
                    (Some(name), _) if camera.shaken == 0 && camera.figure_trembles.is_some_and(|size| size >= 1.) => {
                        format!(
                            "it follows `{name}`, which goes back and forth by {:.1} px in the picture",
                            camera.figure_trembles.unwrap_or_default()
                        )
                    }
                    (Some(name), _) => format!("it follows `{name}` evenly"),
                    (None, _) => "it moves evenly".to_owned(),
                };
                if camera.cuts > 0 {
                    text += &format!(", cuts: {}", camera.cuts);
                }
                if camera.shaken > 0 {
                    text += &format!(", it shakes for {:.1} s and that fades", camera.shaken as f64 * Tick::DT);
                }
                vec![text]
            }
            About::Figures => {
                let bad = |name: &str| self.findings.iter().any(|one| one.about == about && one.entity == name);
                let moving = self.figures.iter().filter(|one| one.way > 0.01 && !bad(&one.name));
                let names: Vec<String> = moving.map(|one| format!("`{}`", one.name)).collect();
                match names.len() {
                    0 if self.figures.is_empty() => Vec::new(),
                    0 => vec!["none moves".into()],
                    1..=4 => {
                        vec![format!("{} {} evenly", names.join(", "), if names.len() == 1 { "moves" } else { "move" })]
                    }
                    n => vec![format!("{} and {} more move evenly", names[..3].join(", "), n - 3)],
                }
            }
            About::Feet => {
                let mut all: Vec<_> = self.feet.iter().filter(|one| one.steps > 0).collect();
                all.sort_by(|a, b| b.slide.total_cmp(&a.slide));
                all.dedup_by(|a, b| a.name == b.name);
                let line = |one: &&super::Steps| {
                    let (name, state) = (&one.name, &one.state);
                    format!("`{name}` slides {:.0} cm in each step at {:.1} m/s (`{state}`)", one.slide, one.speed)
                };
                all.iter().take(3).map(line).collect()
            }
            About::Jump => Vec::new(),
            About::Answer => {
                let mut quick: Vec<(String, u64, String)> = Vec::new();
                for answer in &self.answers {
                    let Some((ticks, what)) = answer.figure.as_ref().or(answer.first.as_ref()) else { continue };
                    match quick.iter_mut().find(|one| one.0 == answer.input) {
                        Some(old) if *ticks < old.1 => (old.1, old.2) = (*ticks, what.clone()),
                        Some(_) => {}
                        None => quick.push((answer.input.clone(), *ticks, what.clone())),
                    }
                }
                let line = |(input, ticks, what): &(String, u64, String)| {
                    let many = if *ticks == 1 { "tick" } else { "ticks" };
                    format!("`{input}` {ticks} {many} ({:.0} ms, {what})", *ticks as f64 * Tick::DT * 1e3)
                };
                let lines: Vec<String> = quick.iter().take(5).map(line).collect();
                if lines.is_empty() { Vec::new() } else { vec![lines.join(", ")] }
            }
            About::Pictures => {
                let Some(late) = &self.late else { return Vec::new() };
                let [step, scene, card] = late.worst;
                let mut text = match late.late60 {
                    0 => "none late at 60 a second".to_owned(),
                    n => format!("{n} of {} late at 60 a second", late.pictures),
                };
                text += &match late.late120 {
                    0 => " or at 120".to_owned(),
                    n => format!(", {n} of {} at 120", late.pictures * 2),
                };
                text += &format!("; the worst after tick {}: step {step:.1} ms, scene {scene:.1} ms", late.tick);
                if late.drawn > 0 {
                    text += &format!(", graphics card {card:.1} ms");
                }
                vec![text]
            }
        }
    }

    fn jump(&self) -> Vec<String> {
        let Some(best) = self.jumps.iter().max_by(|a, b| a.height.total_cmp(&b.height)) else { return Vec::new() };
        let unit = best.unit;
        let mut text = format!(
            "`{}` in tick {}: {:.2} {unit} high, {:.2} s up, {:.2} s down, {:.2} s near the top",
            best.name, best.tick, best.height, best.up, best.down, best.hang
        );
        let share = best.falls / best.rises.max(1e-9);
        text += &match share {
            1.15.. => format!(", falls {share:.1} times as hard as it rises"),
            _ => ", falls no faster than it rises".to_owned(),
        };
        if let Some((input, ticks)) = &best.key {
            let many = if *ticks == 1 { "tick" } else { "ticks" };
            text += &format!(", leaves the ground {ticks} {many} after `{input}`");
        }
        let mut lines = vec![text];
        if self.jumps.len() > 1 {
            lines[0] += &format!(" (the highest of {})", self.jumps.len());
        }
        lines.extend(plot(&best.curve, unit));
        lines
    }

    pub fn to_value(&self) -> Value {
        let n = |value: f64| round(value, 3);
        let findings = self.findings.iter().map(|one| {
            json!({
                "about": one.about.name(), "bad": one.bad, "fault": one.fault, "entity": one.entity, "ticks": one.ticks,
                "size": n(one.size), "unit": one.unit, "what": one.what, "cause": one.cause, "fix": one.fix,
            })
        });
        let camera = self.camera.as_ref().map(|one| {
            json!({
                "made_by": one.made_by, "follows": one.follows, "way_px": n(one.way), "trembles_px": n(one.trembles),
                "figure_trembles_px": one.figure_trembles.map(n), "cuts": one.cuts, "shaken_ticks": one.shaken,
            })
        });
        let figures = self.figures.iter().map(|one| {
            json!({"entity": one.name, "way": n(one.way), "trembles_px": n(one.trembles),
                "most_degrees_in_a_tick": n(one.fastest_turn)})
        });
        let feet = self.feet.iter().map(|one| {
            json!({"entity": one.name, "state": one.state, "steps": one.steps, "slide_cm": n(one.slide),
                "speed": n(one.speed), "ticks": one.ticks})
        });
        let jumps = self.jumps.iter().map(|one| {
            json!({
                "entity": one.name, "tick": one.tick, "height": n(one.height), "up_s": n(one.up), "down_s": n(one.down),
                "top_tenth_s": n(one.hang), "pull_up": n(one.rises), "pull_down": n(one.falls),
                "key": one.key.as_ref().map(|key| &key.0), "ticks_after_key": one.key.as_ref().map(|key| key.1),
                "curve": one.curve.iter().map(|up| n(*up)).collect::<Vec<_>>(),
            })
        });
        let answers = self.answers.iter().map(|one| {
            let part =
                |of: &Option<(u64, String)>| of.as_ref().map(|(ticks, what)| json!({"ticks": ticks, "what": what}));
            json!({"input": one.input, "tick": one.tick, "first": part(&one.first), "in_the_world": part(&one.figure),
                "waited": one.waited})
        });
        let late = self.late.as_ref().map(|one| {
            let parts = |v: [f64; 3]| json!({"step": n(v[0]), "scene": n(v[1]), "graphics_card": n(v[2])});
            json!({
                "pictures": one.pictures, "late_at_60": one.late60, "late_at_120": one.late120,
                "usual_ms": parts(one.usual), "worst_ms": parts(one.worst), "worst_tick": one.tick, "most": one.part,
                "drawn": one.drawn,
            })
        });
        json!({
            "ticks": self.ticks, "size": self.size, "rates": [60, self.rate], "good": self.is_good(),
            "findings": findings.collect::<Vec<_>>(), "camera": camera, "figures": figures.collect::<Vec<_>>(),
            "feet": feet.collect::<Vec<_>>(), "jumps": jumps.collect::<Vec<_>>(),
            "answers": answers.collect::<Vec<_>>(), "pictures": late,
        })
    }
}

impl Display for Motion {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let [from, to] = self.ticks;
        let seconds = (to - from + 1) as f64 * Tick::DT;
        writeln!(
            f,
            "ticks {from} to {to} ({seconds:.1} s), as screens of 60 and {} pictures a second show them, px of {}x{}",
            self.rate, self.size[0], self.size[1]
        )?;
        let mut none = Vec::new();
        for about in About::ALL {
            let name = about.name();
            let own: Vec<_> = self.findings.iter().filter(|one| one.about == about).collect();
            let mut lines = self.fine(about);
            if about == About::Jump {
                lines = self.jump();
            }
            // What is said when all is well would contradict what is wrong.
            let covers = [About::Camera, About::Feet, About::Answer].contains(&about);
            if own.iter().any(|one| one.bad) && covers
                || about == About::Figures && !own.is_empty() && self.figures.len() == 1
            {
                lines.clear();
            }
            if own.is_empty() && lines.is_empty() {
                none.push(name);
                continue;
            }
            for one in &own {
                let ticks = match one.ticks {
                    [a, b] if a == b && one.what.contains(&format!("tick {a}")) => String::new(),
                    [a, b] if a == b => format!(", tick {a}"),
                    [a, b] => format!(", ticks {a} to {b}"),
                };
                let who = if [About::Camera, About::Answer, About::Pictures].contains(&about) {
                    String::new()
                } else {
                    format!("`{}`: ", one.entity)
                };
                writeln!(f, "{name:<8} {} {who}{}{ticks}", if one.bad { "BAD " } else { "note" }, one.what)?;
                writeln!(f, "              why: {}", one.cause)?;
                writeln!(f, "              fix: {}", one.fix)?;
            }
            for (i, line) in lines.iter().enumerate() {
                match i {
                    0 if own.is_empty() => writeln!(f, "{name:<8} ok   {line}")?,
                    _ => writeln!(f, "              {line}")?,
                }
            }
        }
        if !none.is_empty() {
            writeln!(f, "not seen in this script: {}", none.join(", "))?;
        }
        Ok(())
    }
}

#[test]
fn a_curve_in_letters() {
    let lines = plot(&[0., 0.75, 1., 0.75, 0.], "m");
    assert_eq!(lines.len(), ROWS + 1);
    assert_eq!((lines[0].as_str(), lines[5].as_str()), ("  1.00 m |  *", "  0.00 m |*   *"));
}
