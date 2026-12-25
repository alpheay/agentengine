//! Whether feet stay where they stand, and on the ground.
use super::path::middle;
use super::record::{Beat, Stand};
use super::{About, Finding, Steps};
use crate::critic::says;
use agentengine_core::{Tick, Vec3};
use std::collections::BTreeMap;

/// In metres for a person of 1.8 metres. A step that slides less than that looks firm.
pub const SLIDE: f64 = 0.08;
/// So far a sole may be in the ground or above it.
const GAP: f64 = 0.04;
/// Metres in a second. Who is slower stands, and shifts the feet now and then.
const WALKS: f64 = 0.3;
/// A foot below this part of a second does not stand but goes past.
const LEAST: usize = 3;
/// So long nobody stands on one foot who walks.
const LONG: usize = 50;

/// One foot on the ground, from the tick in which it comes down to the one in which it goes up.
struct Stance {
    from: u64,
    to: u64,
    state: String,
    ticks: usize,
    /// Of the foot over the ground, in metres per second.
    slides: f64,
    /// Of the body.
    speed: f64,
    pace: Option<(String, f64)>,
    graph: String,
    /// Between where it goes and where it looks, in degrees.
    aside: f64,
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0., v.z)
}

fn stands(beat: &Beat, entity: agentengine_world::Entity) -> Option<&Stand> {
    beat.stands.iter().find(|stand| stand.entity == entity)
}

/// All steps of one figure that go on evenly. Starts, stops and turns are left out: feet always slide a little then.
fn stances(beats: &[Beat], entity: agentengine_world::Entity) -> Vec<Stance> {
    let all: Vec<Option<&Stand>> = beats.iter().map(|beat| stands(beat, entity)).collect();
    let mut found = Vec::new();
    let feet = all.iter().flatten().map(|stand| stand.feet.len()).max().unwrap_or(0);
    for foot in 0..feet {
        let height = |i: usize| all[i].and_then(|stand| Some((stand.feet.get(foot)?.sole - stand.root).y()));
        let on_ground = |stand: &Stand| stand.walk.is_none_or(|walk| walk.on_ground);
        // The lowest place of a foot in the time around is where it stands, also on a slope.
        let low: Vec<Option<f64>> = (0..all.len())
            .map(|i| {
                // Who jumps pulls the feet up, which says nothing about how they stand.
                let near = (i.saturating_sub(30)..(i + 30).min(all.len())).filter(|i| all[*i].is_some_and(on_ground));
                let near = near.filter_map(height);
                let (low, high) = near.fold((f64::MAX, f64::MIN), |(low, high), y| (low.min(y), high.max(y)));
                (high >= low).then(|| low + (0.12 * (high - low)).max(0.012))
            })
            .collect();
        let down = |i: usize| height(i).zip(low[i]).is_some_and(|(y, low)| y <= low);
        let mut run: Vec<(usize, f64, f64, f64)> = Vec::new();
        for i in 1..=all.len() {
            let pair = all.get(i).copied().flatten().zip(all[i - 1]).filter(|(now, old)| {
                let steady = now.settled && now.state == old.state && !beats[i].broken;
                let turned = now.way.angle_to(old.way).to_degrees();
                steady && turned < 1.5 && !beats[i].cuts.contains(&entity) && on_ground(now) && on_ground(old)
            });
            let step = pair.filter(|_| down(i) && down(i - 1)).and_then(|(now, old)| {
                let moved = now.feet.get(foot)?.toe - old.feet.get(foot)?.toe - now.carried;
                let moved = flat(moved).length() * Tick::RATE as f64;
                let body = flat(now.root - old.root - now.carried);
                let aside = if body.length() > 1e-4 { body.angle_to(flat(now.way)).to_degrees() } else { 0. };
                Some((i, moved, body.length() * Tick::RATE as f64, aside))
            });
            if let Some(step) = step {
                run.push(step);
                continue;
            }
            let run = std::mem::take(&mut run);
            let Some(stand) = run.last().and_then(|last| all[last.0]).filter(|_| run.len() >= LEAST) else { continue };
            let speeds: Vec<f64> = run.iter().map(|step| step.2).collect();
            let (slow, fast) = speeds.iter().fold((f64::MAX, 0_f64), |(a, b), v| (a.min(*v), b.max(*v)));
            // Whoever gets faster has not found the pace yet.
            if fast - slow > 0.3 + 0.2 * fast {
                continue;
            }
            found.push(Stance {
                from: beats[run[0].0].tick,
                to: beats[run[run.len() - 1].0].tick,
                state: stand.state.clone(),
                ticks: run.len(),
                slides: middle(run.iter().map(|step| step.1).collect()),
                speed: middle(speeds),
                pace: stand.pace.clone(),
                graph: stand.graph.clone(),
                aside: middle(run.iter().map(|step| step.3).collect()),
            });
        }
    }
    found.sort_by_key(|stance| stance.from);
    found
}

impl Stance {
    /// Metres from its first tick to its last.
    fn way(&self) -> f64 {
        self.slides * self.ticks as f64 / Tick::RATE as f64
    }
}

/// From which tick to which each foot stands, and how many centimetres it slides meanwhile.
pub fn slides(beats: &[Beat], entity: agentengine_world::Entity, size: f64) -> Vec<(f64, f64, f64)> {
    let all = stances(beats, entity).into_iter().filter(|stance| stance.speed > WALKS * size);
    all.map(|stance| (stance.from as f64 - 1., stance.to as f64, stance.way() * 100.)).collect()
}

/// `figures` are the entities with their names and heights.
pub fn judge(
    beats: &[Beat],
    figures: &[(agentengine_world::Entity, String, f64)],
    findings: &mut Vec<Finding>,
) -> Vec<Steps> {
    let mut reports = Vec::new();
    for (entity, name, height) in figures {
        let size = (height / 1.8).clamp(0.2, 20.);
        let mut groups: BTreeMap<String, Vec<Stance>> = BTreeMap::new();
        for stance in stances(beats, *entity).into_iter().filter(|stance| stance.speed > WALKS * size) {
            groups.entry(stance.state.clone()).or_default().push(stance);
        }
        for (state, group) in groups {
            // An animal that walks slowly also has a foot down for so long, but there it stays where it is.
            let still = group.iter().any(|stance| stance.ticks >= LONG && stance.way() > SLIDE * size);
            let slides = middle(group.iter().map(Stance::way).collect());
            let speed = middle(group.iter().map(|stance| stance.speed).collect());
            let report = Steps {
                name: name.clone(),
                state: state.clone(),
                steps: group.len(),
                slide: slides * 100.,
                speed,
                ticks: [group[0].from, group[group.len() - 1].to],
            };
            let worst = group.iter().max_by(|a, b| a.way().total_cmp(&b.way())).unwrap_or(&group[0]);
            // Whoever slides on purpose makes no steps.
            let on_purpose = says(&state, &["slide", "slides", "sliding", "skid", "glide", "skate", "ski", "surf"]);
            if (slides > SLIDE * size || still) && !on_purpose {
                let (cause, fix) = why(worst, still);
                let what = if still {
                    format!("the feet slide {speed:.1} m in each second, because the legs do not walk (`{state}`)")
                } else {
                    let speed = format!("{speed:.1} m/s");
                    format!(
                        "a foot slides {:.0} cm in each step at {speed} (`{state}`, {} steps)",
                        slides * 100.,
                        group.len()
                    )
                };
                findings.push(Finding {
                    about: About::Feet,
                    bad: true,
                    fault: "slides",
                    entity: name.clone(),
                    ticks: report.ticks,
                    size: slides * 100.,
                    unit: "cm",
                    what,
                    cause,
                    fix,
                });
            }
            reports.push(report);
        }
        heights(beats, *entity, name, size, findings);
    }
    reports
}

fn why(stance: &Stance, still: bool) -> (String, String) {
    let Stance { state, graph, speed, .. } = stance;
    if graph.is_empty() {
        return (
            format!("the clip `{state}` is played as it is, at whatever speed the figure moves"),
            "give the animator `graph = \"person\"`, whose steps follow the speed of a `Character`, or a graph of your \
             own with `pace = \"speed\"` in its states"
                .into(),
        );
    }
    match &stance.pace {
        None => (
            format!("the state `{state}` of the graph `{graph}` has no `pace`, so its steps are always equally quick"),
            format!("write `pace = \"speed\"` below `[states.{state}]`, with a parameter `speed` in metres per second"),
        ),
        Some((name, told)) if (told - speed).abs() > 0.15 * speed + 0.1 => (
            format!("the graph is told `{name}` = {told:.1}, but the figure moves with {speed:.1} m/s"),
            format!(
                "tell it how fast it really is, in metres per second and after it has moved: `animator.set(\"{name}\", \
                 speed)`. For a figure with a `Character` on it or on its parent the engine does it by itself"
            ),
        ),
        Some(_) if stance.aside > 40. => (
            format!("it goes {:.0} degrees to the side of where it looks, with a clip that goes ahead", stance.aside),
            "turn it to where it goes (`turns = {}`), or blend clips for the sides with `blend` and `blend_y`".into(),
        ),
        Some((name, _)) => (
            format!(
                "`{name}` is right, but {}",
                if still { "no clip of this state walks" } else { "no clip of this state is made for this speed" }
            ),
            "steps become at most twice as quick, and slower down to 0.4: blend a slower or a faster clip in `clips`, \
             or move the figure at the speed of its clips (`describe MODEL` tells it)"
                .into(),
        ),
    }
}

fn highest(all: &[f64]) -> f64 {
    all.iter().copied().fold(f64::MIN, f64::max)
}

/// How much higher the ground is below one foot than below another.
fn uneven(stand: &Stand, gaps: &[f64]) -> f64 {
    let below: Vec<f64> = stand.feet.iter().zip(gaps).map(|(foot, gap)| foot.sole.y() - gap).collect();
    highest(&below) - below.iter().copied().fold(f64::MAX, f64::min)
}

/// Soles in the ground or above it.
fn heights(beats: &[Beat], entity: agentengine_world::Entity, name: &str, size: f64, findings: &mut Vec<Finding>) {
    let mut all: Vec<Option<&Stand>> = beats.iter().map(|beat| stands(beat, entity)).collect();
    // Who has just come still blends out of the pose in which its model was made.
    let present = all.iter().filter(|stand| stand.is_some()).count();
    all.iter_mut().filter(|stand| stand.is_some()).take(if present > 40 { 12 } else { 0 }).for_each(|one| *one = None);
    // How far each foot is above the root of the figure.
    let feet = |stand: &Stand| stand.feet.iter().map(|foot| foot.sole.y() - stand.root.y()).collect::<Vec<f64>>();
    // The tick, the figure, how far its soles are above the ground, and whether it stands there at rest.
    let mut seen: Vec<(u64, &Stand, &[f64], bool)> = Vec::new();
    // Who runs has both feet in the air at times, so what counts is how low they come in the time around.
    let mut carries: Vec<f64> = Vec::new();
    for (i, stand) in all.iter().enumerate() {
        let Some((stand, gaps)) = stand.and_then(|stand| Some((stand, stand.gaps.as_deref()?))) else { continue };
        let lowest = gaps.iter().zip(feet(stand)).enumerate().min_by(|a, b| a.1.0.total_cmp(b.1.0));
        let Some((foot, (gap, own))) = lowest else { continue };
        let near = all[i.saturating_sub(24)..(i + 24).min(all.len())].iter().flatten();
        let near = near.filter(|other| other.walk.is_none_or(|walk| walk.on_ground));
        // The same foot: on a slope the others stand higher or lower.
        let low = near.filter_map(|other| feet(other).get(foot).copied()).fold(f64::MAX, f64::min);
        carries.push(gap - own + low);
        // Who stands has all feet down. A figure without a `Character` is moved by the game.
        let moved = |old: &Stand| flat(stand.root - old.root).length() * Tick::RATE as f64;
        let speed = match stand.walk {
            Some(walk) => flat(walk.velocity).length(),
            None => i.checked_sub(1).and_then(|before| all[before]).map_or(0., moved),
        };
        // Who has fallen is let down into the ground, and who comes is pushed out of it.
        let before = i.checked_sub(1).and_then(|before| all[before]);
        let lifted = before.map_or(0., |old| (stand.root - old.root - stand.carried).y().abs());
        if stand.walk.is_none() && speed < 0.1 && lifted > 0.002 * size {
            carries.pop();
            continue;
        }
        // At the edge of a step one foot stands in the air, and nobody minds.
        let rests = stand.settled && speed < 0.1 && uneven(stand, gaps) <= 0.3 * size;
        seen.push((beats[i].tick, stand, gaps, rests));
    }
    let far: Vec<f64> = seen.iter().filter(|(.., rests)| *rests).map(|(_, _, gaps, _)| highest(gaps)).collect();
    let plants = seen.iter().any(|(_, stand, ..)| stand.plants);
    let many = |list: &[f64], bad: &dyn Fn(f64) -> bool| {
        let bad: Vec<f64> = list.iter().copied().filter(|gap| bad(*gap)).collect();
        (bad.len() >= 3 && bad.len() * 3 >= list.len()).then(|| middle(bad))
    };
    let (sinks, floats) = (|gap: f64| gap < -GAP * size, |gap: f64| gap > GAP * size);
    let sunk = many(&carries, &sinks);
    let above = many(&carries, &floats);
    let one = many(&far, &floats).filter(|_| sunk.is_none() && above.is_none());
    let Some(gap) = sunk.or(above).or(one) else { return };
    let ticks = [seen[0].0, seen[seen.len() - 1].0];
    // Whether the ground is as high below one foot as below the other.
    let told = || seen.iter().filter(|(.., rests)| one.is_none() || *rests);
    let even = told().filter(|(_, stand, gaps, _)| uneven(stand, gaps) < 0.02 * size);
    let even = even.count() * 2 > told().count();
    let centimetres = gap.abs() * 100.;
    let (fault, what) = match (gap < 0., one.is_some()) {
        (true, _) => ("sinks", format!("its soles are {centimetres:.0} cm in the ground")),
        (false, false) => ("floats", format!("it stands {centimetres:.0} cm above the ground")),
        (false, true) => ("floats", format!("one of its feet hangs {centimetres:.0} cm above the ground")),
    };
    let (cause, fix) = if !even && !plants {
        ("the ground is not even there, and its feet do not know that", "give the figure `feet = {}`")
    } else if !even {
        (
            "the ground is not even there, and it is further away than the legs can reach",
            "make `reach` of its `feet` larger, or the steps of the ground lower",
        )
    } else {
        (
            "the whole figure is too high or too low: it begins at its feet, and its collider begins somewhere else",
            "the `offset` of a capsule of a height of 1.8 is [0, 0.9, 0] for a figure on the same entity; what is \
             drawn as ground can also lie elsewhere than its collider (`shot --overlay physics`)",
        )
    };
    findings.push(Finding {
        about: About::Feet,
        bad: true,
        fault,
        entity: name.to_owned(),
        ticks,
        size: centimetres,
        unit: "cm",
        what,
        cause: cause.into(),
        fix: fix.into(),
    });
}
