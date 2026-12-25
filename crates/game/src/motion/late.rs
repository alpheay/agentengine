//! Keys that are answered late, and pictures that come late.
use super::answer::Answer;
use super::path::middle;
use super::record::{Beat, Log};
use super::{About, Finding, Late};
use agentengine_core::Tick;

/// Ticks until the picture answers. A person feels a tenth of a second, and the screen adds some more.
const SLOW: u64 = 4;
const DULL: u64 = 3;

pub fn answers(log: &Log, findings: &mut Vec<Finding>) {
    let time = |ticks: u64| ticks as f64 * Tick::DT * 1e3;
    let mut worst: Vec<(&Answer, u64)> = Vec::new();
    for answer in &log.answers {
        // An interface that only blinks is no answer to somebody who wants to jump, but then nothing else may come.
        let Some((ticks, _)) = answer.figure.as_ref().or(answer.first.as_ref()) else { continue };
        match worst.iter_mut().find(|(old, _)| old.input == answer.input) {
            // What is quick once can be quick. The others had something to wait for.
            Some(old) if *ticks < old.1 || old.0.busy && !answer.busy => *old = (answer, *ticks),
            Some(_) => {}
            None => worst.push((answer, *ticks)),
        }
    }
    for (answer, ticks) in worst.into_iter().filter(|(_, ticks)| *ticks >= DULL) {
        let first = answer.first.as_ref().filter(|(first, _)| *first < ticks);
        let before = first.map_or_else(String::new, |(ticks, what)| format!(" ({what} answers after {ticks})"));
        let what = answer.figure.as_ref().or(answer.first.as_ref()).map_or("nothing", |(_, what)| what);
        findings.push(Finding {
            about: About::Answer,
            bad: ticks >= SLOW && !answer.edited && !answer.busy,
            fault: "late",
            entity: answer.input.clone(),
            ticks: [answer.tick, answer.tick + ticks],
            size: time(ticks),
            unit: "ms",
            what: format!(
                "the picture answers to `{}` after {ticks} ticks ({:.0} ms), and {what} is the first{before}",
                answer.input,
                time(ticks)
            ),
            cause: format!(
                "the key was seen in tick {}, and nothing that can be seen has changed before tick {}",
                answer.tick + 1,
                answer.tick + ticks
            ),
            fix: if answer.edited {
                "the state was changed just before, and things may still fall or come to rest: let 30 ticks pass after \
                 `set`, and press then"
            } else if answer.busy {
                "a blow, a jump, a fall or a strike went on just then. If the key shall count all the same, end that movement \
                 with it, or keep the key until it is over"
            } else {
                "do the first bit of it in the tick that gets the command: a pose, a speed, a sound. Look for a \
                 buffer, a timer or a state that waits, and for a speed that grows too slowly to be seen"
            }
            .into(),
        });
    }
    let silent = log.answers.iter().find(|answer| {
        let same = |other: &&Answer| other.input == answer.input && other.first.is_some();
        answer.first.is_none() && !answer.busy && answer.waited >= 40 && !log.answers.iter().any(|other| same(&other))
    });
    if let Some(answer) = silent {
        findings.push(Finding {
            about: About::Answer,
            bad: false,
            fault: "silent",
            entity: answer.input.clone(),
            ticks: [answer.tick, answer.tick + answer.waited],
            size: time(answer.waited),
            unit: "ms",
            what: format!("nothing in the picture answers to `{}` within {} ticks", answer.input, answer.waited),
            cause: "the game does nothing with it at that moment, or nobody can see that it does".into(),
            fix: "show at least that it was heard: a sound, a shake of the head, a word".into(),
        });
    }
}

/// The three parts of the work for a picture.
fn parts(beats: &[Beat]) -> Vec<[f64; 3]> {
    let mut card = beats.iter().find_map(|beat| beat.card).unwrap_or(0.);
    beats
        .iter()
        .map(|beat| {
            card = beat.card.unwrap_or(card);
            [beat.step, beat.scene, card]
        })
        .collect()
}

pub fn judge(log: &Log, findings: &mut Vec<Finding>) -> Option<Late> {
    let all = parts(&log.beats);
    let sum = |parts: &[f64; 3]| parts.iter().sum::<f64>();
    let (worst, longest) = all.iter().enumerate().max_by(|(_, a), (_, b)| sum(a).total_cmp(&sum(b)))?;
    let usual: [f64; 3] = std::array::from_fn(|i| middle(all.iter().map(|parts| parts[i]).collect()));
    let budget = |rate: f64| 1e3 / rate;
    let late60: Vec<usize> = (0..all.len()).filter(|i| sum(&all[*i]) > budget(60.)).collect();
    // Of two pictures only the first has a tick before it.
    let late120 = all.iter().map(|parts| {
        let second = parts[1] + parts[2];
        usize::from(sum(parts) > budget(120.)) + usize::from(second > budget(120.))
    });
    let late120 = late120.sum();
    const NAMES: [&str; 3] = ["step", "scene", "graphics card"];
    let most = |i: usize| {
        let over = |part: usize| if late60.len() * 2 > all.len() { all[i][part] } else { all[i][part] - usual[part] };
        (0..3).max_by(|a, b| over(*a).total_cmp(&over(*b))).unwrap_or(0)
    };
    let part = most(worst);
    let report = Late {
        pictures: all.len(),
        late60: late60.len(),
        late120,
        usual,
        worst: *longest,
        tick: log.beats[worst].tick,
        part: NAMES[part],
        drawn: log.beats.iter().filter(|beat| beat.card.is_some()).count(),
    };
    if !late60.is_empty() {
        // One can be the fault of the computer, which has other things to do.
        let bad = late60.len() >= 3 && !log.busy;
        let ticks = [log.beats[late60[0]].tick, log.beats[late60[late60.len() - 1]].tick];
        let gaps = middle(late60.windows(2).map(|w| (w[1] - w[0]) as f64).collect());
        // Only if that goes on through all of it.
        let often = (late60[late60.len() - 1] - late60[0]) * 2 > all.len();
        let rhythm =
            if bad && often && gaps >= 2. { format!(", one about every {gaps:.0} ticks") } else { String::new() };
        let [step, scene, card] = report.worst;
        // What the game has done just then, if its log says something.
        let told = &log.beats[worst].told;
        let (cause, fix) = match part {
            0 => (
                format!("`step` took {step:.1} ms there, and {:.1} ms in most ticks", usual[0]),
                "do less in one tick: spread what comes all at once over several, search in a smaller circle, and find \
                 what the tick does with `step 1 --diff`",
            ),
            1 => (
                format!("describing the scene and the interface took {scene:.1} ms there, usually {:.1} ms", usual[1]),
                "look into `draw` and `ui`, and at how many things are drawn: `inspect` counts them",
            ),
            _ => (
                format!("the graphics card took {card:.1} ms there, usually {:.1} ms", usual[2]),
                "`stats 30` shows how long each pass takes. A picture that is slow once uses something for the first \
                 time",
            ),
        };
        findings.push(Finding {
            about: About::Pictures,
            bad,
            fault: "late",
            entity: NAMES[part].into(),
            ticks,
            size: sum(longest),
            unit: "ms",
            what: format!(
                "{} of {} pictures come late at 60 a second{rhythm}: the worst after tick {} took {:.1} ms",
                late60.len(),
                all.len(),
                report.tick,
                sum(longest)
            ),
            cause: match told.is_empty() {
                true => cause,
                false => format!("{cause}. In that tick the log has: {}", told[..told.len().min(3)].join(", ")),
            },
            fix: if bad {
                fix
            } else if !told.is_empty() {
                "what the log has there is likely what took the time: run it again, and if the same is late again it was \
                 that"
            } else if log.busy {
                "run it again when the computer has nothing else to do: the same tick took very different times"
            } else {
                "run it again: one alone can come from another program, and the log has nothing of the game in that tick"
            }
            .into(),
        });
    }
    Some(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_took_the_time_is_told_and_a_busy_computer_is_no_fault() {
        let beat = |tick: u64| Beat {
            tick,
            step: if tick.is_multiple_of(30) { 40. } else { 1. },
            scene: 2.,
            ..Beat::default()
        };
        let mut log = Log { beats: (1..=120).map(beat).collect(), ..Log::default() };
        log.beats[0].card = Some(3.);
        let mut findings = Vec::new();
        let late = judge(&log, &mut findings).unwrap();
        assert_eq!((late.late60, late.late120, late.part, late.tick), (4, 4, "step", 120));
        assert!(findings[0].bad && findings[0].what.contains("one about every 30 ticks"), "{findings:?}");
        log.busy = true;
        findings.clear();
        judge(&log, &mut findings);
        assert!(!findings[0].bad && findings[0].fix.contains("nothing else to do"), "{findings:?}");
        // One alone is a word and no fault.
        log = Log { beats: (1..=40).map(beat).collect(), ..Log::default() };
        findings.clear();
        judge(&log, &mut findings);
        assert!(!findings[0].bad && findings[0].fix.contains("nothing of the game"), "{findings:?}");
        // Unless the game has done something then, also on a busy computer.
        log.beats[29].told = vec!["{\"saved\":\"auto\"}".into()];
        log.busy = true;
        findings.clear();
        judge(&log, &mut findings);
        let (cause, fix) = (&findings[0].cause, &findings[0].fix);
        assert!(cause.ends_with("the log has: {\"saved\":\"auto\"}") && fix.contains("likely"), "{findings:?}");
    }
}
