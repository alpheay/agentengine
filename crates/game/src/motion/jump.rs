//! The curve of a jump.
use super::judge::Scene;
use super::record::{Id, Track, View};
use super::{About, Finding, Jump};
use agentengine_core::{Tick, Vec3};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Lower than this part of the body it is a bump.
const LOW: f64 = 0.12;
/// How hard a jump falls and rises for its size, in body heights per second per second. The earth pulls a person of
/// 1.8 metres with 5.4 of them, and most action games with twice to five times as much.
const FLOATS: f64 = 4.;
const LIGHT: f64 = 8.;
/// Seconds in the air, however high it goes: so long nobody wants to wait who could steer.
const AGES: f64 = 2.4;
const LONG: f64 = 1.2;
/// So long after a key it still belongs to that, and so long it most likely does.
const KEY: u64 = 30;
const SOON: u64 = 12;

/// How high something is at the end of each tick, and whether it stands, if it knows that.
struct Height {
    tick: u64,
    up: f64,
    stands: Option<bool>,
}

fn heights(scene: &Scene, id: Id, track: &Track) -> Vec<Vec<Height>> {
    let log = scene.log;
    let mut runs: Vec<Vec<Height>> = vec![Vec::new()];
    let flies = |id: Id| {
        let Id::Entity(entity) = id else { return false };
        let mut stands = log.beats.iter().flat_map(|beat| &beat.stands).filter(|stand| stand.entity == entity);
        // Whoever sits in something goes up with it.
        stands.any(|stand| stand.walk.map_or(stand.rests, |walk| walk.flies))
    };
    if flies(id) {
        return runs;
    }
    let ends = log.beats.iter().map(|beat| beat.picture);
    let start = log.start.iter().find(|stand| Id::Entity(stand.entity) == id);
    if let (Some(stand), Some(beat)) = (start, log.beats.first()) {
        let (up, stands) = (stand.walk.map_or(Vec3::UP, |walk| walk.up), stand.walk.map(|walk| walk.on_ground));
        runs[0].push(Height { tick: beat.tick.saturating_sub(1), up: stand.root.dot(up), stands });
    }
    let mut carried = Vec3::ZERO;
    for (beat, (_, place)) in log.beats.iter().zip(track.at(ends)) {
        let stand = beat.stands.iter().find(|stand| Id::Entity(stand.entity) == id);
        let cut = matches!(id, Id::Entity(entity) if beat.cuts.contains(&entity) && !scene.always.contains(&entity));
        if beat.broken || cut {
            runs.push(Vec::new());
        }
        let up = stand.and_then(|stand| stand.walk).map_or(Vec3::UP, |walk| walk.up);
        let at = stand.map(|stand| stand.root).or(place.map(|place| place.at));
        match at {
            // A lift is no jump.
            Some(at) => {
                carried += stand.map_or(Vec3::ZERO, |stand| stand.carried);
                let stands = stand.and_then(|stand| stand.walk).map(|walk| walk.on_ground);
                if let Some(run) = runs.last_mut() {
                    run.push(Height { tick: beat.tick, up: (at - carried).dot(up), stands });
                }
            }
            None => runs.push(Vec::new()),
        }
    }
    runs
}

/// Where it leaves the ground and where it comes down again, as places in the list. The last one can go on.
fn flights(run: &[Height], body: f64) -> Vec<[usize; 2]> {
    let mut found = Vec::new();
    let mut i = 1;
    let speed = |i: usize| (run[i].up - run[i - 1].up) * Tick::RATE as f64;
    while i < run.len() {
        let leaves = match (run[i - 1].stands, run[i].stands) {
            (Some(before), Some(now)) => before && !now && speed(i) > 0.5 * body,
            // Without anybody who tells it: from rest to a rise that is as fast as nobody walks up.
            _ => {
                i > 2
                    && speed(i) > 1.5 * body
                    && speed(i - 1).abs() < 0.2 * speed(i)
                    && speed(i - 2).abs() < 0.2 * speed(i)
            }
        };
        if !leaves {
            i += 1;
            continue;
        }
        let from = i - 1;
        let mut to = i + 1;
        while to < run.len() {
            let down = match run[to].stands {
                Some(stands) => stands,
                // It stops falling at once.
                None => speed(to - 1) < -0.5 * body && speed(to) > 0.3 * speed(to - 1),
            };
            if down {
                break;
            }
            to += 1;
        }
        found.push([from, to]);
        i = to + 1;
    }
    found
}

/// What was pressed not long before the ground was left after this tick, each once with how many ticks before, the last
/// one first.
fn keys(pressed: &[(String, u64)], tick: u64) -> Vec<(&str, u64)> {
    let mut all: Vec<(&str, u64)> = Vec::new();
    for (input, at) in pressed.iter().rev().filter(|(_, at)| *at <= tick && at + KEY >= tick) {
        if !all.iter().any(|(known, _)| known == input) {
            all.push((input, tick + 1 - at));
        }
    }
    all
}

/// One key is for jumping. Whoever goes ahead over a stone, or is thrown by a blow, leaves the ground by itself, and
/// another key can have been pressed shortly before that. So it is the one that came before the most jumps, did not
/// come long before, was not pressed for something else, and came last.
fn own_key<'a>(jumps: &[Vec<(&'a str, u64)>], pressed: &[(String, u64)]) -> Option<&'a str> {
    let mut known: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    for (input, ticks) in jumps.iter().flatten() {
        let (count, all) = known.entry(input).or_default();
        (*count, *all) = (*count + 1, *all + ticks);
    }
    let vain = |input: &str, count: usize| pressed.iter().filter(|(own, _)| own == input).count() - count;
    let rank = |(input, (count, ticks)): &(&'a str, (usize, u64))| {
        let (count, ticks) = (*count, *ticks);
        let mean = ticks / count as u64;
        (Reverse(count), mean > SOON, vain(input, count), mean)
    };
    known.into_iter().min_by_key(rank).map(|(input, _)| input)
}

pub fn judge(scene: &Scene, id: Id, track: &Track, findings: &mut Vec<Finding>) -> Vec<Jump> {
    let body = (track.half * 2.).max(0.05);
    let flat = scene.log.views.iter().any(|view| !matches!(view, View::Space(_)));
    let unit = if flat { "units" } else { "m" };
    let (mut jumps, mut before) = (Vec::<Jump>::new(), Vec::new());
    let mut open = None;
    let end = scene.log.beats.last().map(|beat| beat.tick);
    for run in heights(scene, id, track) {
        for [from, to] in flights(&run, body) {
            if to == run.len() && run.last().map(|one| one.tick) != end {
                // It fell out of the world and began again.
                continue;
            }
            if to == run.len() {
                let height = run[from..].iter().map(|one| one.up - run[from].up).fold(0., f64::max);
                open = (height > LOW * body).then(|| [run[from + 1].tick, run[to - 1].tick]).or(open);
                continue;
            }
            let curve: Vec<f64> = run[from..=to].iter().map(|one| one.up - run[from].up).collect();
            let (top, height) =
                curve.iter().enumerate().fold((0, 0.), |best, (i, up)| if *up > best.1 { (i, *up) } else { best });
            if height < LOW * body || top == 0 || top == curve.len() - 1 {
                continue;
            }
            let end = curve[curve.len() - 1];
            // Between the ticks, because a jump of 30 ticks is not known well in whole ones.
            let (up, down) = (top as f64 * Tick::DT, (curve.len() - 1 - top) as f64 * Tick::DT);
            let hang = curve.iter().filter(|up| **up >= height * 0.9).count() as f64 * Tick::DT;
            let pull = |way: f64, seconds: f64| 2. * way / (seconds * seconds);
            let tick = run[from].tick;
            before.push(keys(&scene.log.pressed, tick));
            jumps.push(Jump {
                name: track.name.clone(),
                tick: run[from + 1].tick,
                height,
                up,
                down,
                hang,
                rises: pull(height, up),
                falls: pull(height - end, down),
                key: None,
                unit,
                curve,
            });
        }
    }
    if let Some(ticks) = open.filter(|_| jumps.is_empty()) {
        findings.push(Finding {
            about: About::Jump,
            bad: false,
            fault: "unfinished",
            entity: track.name.clone(),
            ticks,
            size: (ticks[1] - ticks[0]) as f64 * Tick::DT,
            unit: "s",
            what: "it is still in the air at the end, so its jump cannot be judged".into(),
            cause: format!("the script ends {} ticks after it has left the ground", ticks[1] - ticks[0]),
            fix: "let the script go on, with one more `step 60` at the end".into(),
        });
    }
    let Some(best) = jumps.iter().max_by(|a, b| a.height.total_cmp(&b.height)) else { return jumps };
    let (pull, seconds) = ((best.rises + best.falls) / 2. / body, best.up + best.down);
    if pull < LIGHT || seconds > LONG {
        let floats = pull < FLOATS || seconds > AGES;
        let slower = if best.falls > best.rises * 1.25 { "" } else { ", and it falls no faster than it rises" };
        // As high as before, but as quick as in most games.
        let harder = (LIGHT * 1.5 / pull).max(seconds * seconds).max(1.5);
        findings.push(Finding {
            about: About::Jump,
            bad: floats,
            fault: "floats",
            entity: track.name.clone(),
            ticks: [best.tick, best.tick + best.curve.len() as u64 - 2],
            size: seconds,
            unit: "s",
            what: format!(
                "the jump {}: {seconds:.2} s in the air for {:.2} {unit}{slower}",
                if floats { "floats" } else { "is slow for a game of action" },
                best.height,
            ),
            cause: format!(
                "the pull is {:.1} {unit}/s² for a body of {body:.1} {unit}: {}",
                (best.rises + best.falls) / 2.,
                match pull {
                    ..FLOATS => "less than on the earth",
                    FLOATS..LIGHT => "as on the earth, where nobody jumps that high",
                    _ => "too little for a jump that high",
                }
            ),
            fix: format!(
                "pull {harder:.1} times as hard (`gravity_scale` of the character) and jump off {:.1} times as fast: \
                 as high as before in {:.2} s. Pull still harder while it falls, or when the key is let go",
                harder.sqrt(),
                seconds / harder.sqrt()
            ),
        });
    }
    let own = own_key(&before, &scene.log.pressed);
    for (jump, keys) in jumps.iter_mut().zip(&before) {
        let meant = own.and_then(|own| keys.iter().find(|(input, _)| *input == own));
        jump.key = meant.or(keys.first()).map(|(input, ticks)| ((*input).to_owned(), *ticks));
    }
    let keyed = jumps.iter().filter_map(|jump| Some((jump, jump.key.as_ref()?)));
    let late = keyed.filter(|(_, (input, _))| Some(input.as_str()) == own).max_by_key(|(_, (_, ticks))| *ticks);
    if let Some((jump, (input, ticks))) = late.filter(|(_, (_, ticks))| *ticks >= 6) {
        findings.push(Finding {
            about: About::Jump,
            bad: *ticks >= 9,
            fault: "late",
            entity: track.name.clone(),
            ticks: [jump.tick - ticks, jump.tick],
            size: *ticks as f64 * Tick::DT * 1e3,
            unit: "ms",
            what: format!(
                "it leaves the ground {ticks} ticks ({:.0} ms) after `{input}`",
                *ticks as f64 * Tick::DT * 1e3
            ),
            cause: "something comes before the jump: a wind-up, a state that has to end, or a rule that waits".into(),
            fix: "leave the ground in the first tick, and let the clip begin where the body goes up".into(),
        });
    }
    jumps
}

#[test]
fn the_key_for_jumping_is_not_the_one_before() {
    let log =
        |all: &[(&str, u64)]| -> Vec<(String, u64)> { all.iter().map(|(key, at)| ((*key).into(), *at)).collect() };
    let key = |pressed: &[(&str, u64)], left: &[u64]| {
        let pressed = log(pressed);
        let jumps: Vec<_> = left.iter().map(|tick| keys(&pressed, *tick)).collect();
        own_key(&jumps, &pressed).map(str::to_owned)
    };
    assert_eq!(key(&[("alt", 10), ("space", 35)], &[36]).unwrap(), "space");
    // Both in the same tick, but nobody jumps from walking.
    assert_eq!(key(&[("ahead", 10), ("space", 10), ("ahead", 90)], &[11]).unwrap(), "space");
    // A stone on the way after a dash, and two jumps.
    assert_eq!(key(&[("alt", 10), ("space", 80), ("space", 160)], &[36, 81, 161]).unwrap(), "space");
    assert_eq!(key(&[("alt", 10)], &[90]), None);
    // `space` was pressed once in the air too.
    assert_eq!(key(&[("alt", 10), ("space", 35), ("space", 50)], &[37]).unwrap(), "space");
}
