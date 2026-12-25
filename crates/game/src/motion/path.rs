//! What is wrong with a movement, from its places over time alone.
use std::ops::Range;

/// A place over time. What the numbers of a place mean is up to who made it: pixels, degrees or metres.
#[derive(Clone, Debug, Default)]
pub struct Path<const N: usize> {
    pub seconds: Vec<f64>,
    /// The tick after which each picture is drawn.
    pub ticks: Vec<u64>,
    pub at: Vec<[f64; N]>,
    /// Here something else begins: it was put there, or it was not seen before.
    pub breaks: Vec<bool>,
}

/// Something goes back and forth faster than anybody wants to.
#[derive(Clone, Debug, PartialEq)]
pub struct Tremble {
    pub range: Range<usize>,
    /// The number of the place that does it most.
    pub axis: usize,
    /// From one end of a swing to the other, in the middle of all swings.
    pub size: f64,
    /// How long one swing takes, in seconds.
    pub swing: f64,
    /// It gets weaker and ends, like a shaking after a blow.
    pub fades: bool,
}

/// It went further in one tick than in those before and after.
#[derive(Clone, Debug, PartialEq)]
pub struct Jump {
    /// Of the first place after it.
    pub index: usize,
    pub size: f64,
}

/// What the eye can follow. A swing that takes longer is a movement, such as the head of somebody who walks.
const SWING: f64 = 1. / 15.;
/// So many swings in a row are no accident: a start, a stop and a landing give two or three.
const SWINGS: usize = 6;
/// The middle of so many seconds is the smooth way.
const SMOOTH: f64 = 0.12;

fn length(v: impl Iterator<Item = f64>) -> f64 {
    v.map(|v| v * v).sum::<f64>().sqrt()
}
pub fn distance<const N: usize>(a: &[f64; N], b: &[f64; N]) -> f64 {
    length(a.iter().zip(b).map(|(a, b)| a - b))
}
pub fn middle(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.)
}

impl<const N: usize> Path<N> {
    pub fn push(&mut self, seconds: f64, tick: u64, at: [f64; N], breaks: bool) {
        self.seconds.push(seconds);
        self.ticks.push(tick);
        self.at.push(at);
        self.breaks.push(breaks || self.at.len() == 1);
    }
    pub fn len(&self) -> usize {
        self.at.len()
    }
    /// The parts that belong together.
    pub fn pieces(&self) -> Vec<Range<usize>> {
        let mut starts: Vec<usize> = (0..self.len()).filter(|i| self.breaks[*i]).collect();
        starts.push(self.len());
        starts.windows(2).map(|w| w[0]..w[1]).collect()
    }
    /// How far it went altogether, and from its first to its last place.
    pub fn way(&self, range: Range<usize>) -> (f64, f64) {
        let steps = range.clone().skip(1).filter(|i| !self.breaks[*i]);
        let all = steps.map(|i| distance(&self.at[i], &self.at[i - 1])).sum();
        let ends = self.at.get(range.start).zip(self.at.get(range.end.wrapping_sub(1)));
        (all, ends.map_or(0., |(a, b)| distance(a, b)))
    }

    /// How fast it moves between two pictures of the same tick, compared to two pictures with a tick between them.
    /// 1 for what is drawn between the ticks, and 0 for what only the ticks move. `None` if it hardly moves, or if no
    /// tick has two pictures.
    pub fn between_ticks(&self, range: Range<usize>) -> Option<f64> {
        let (mut within, mut across) = ([0.; 2], [0.; 2]);
        for i in range.skip(1).filter(|i| !self.breaks[*i]) {
            let sum = if self.ticks[i] == self.ticks[i - 1] { &mut within } else { &mut across };
            sum[0] += distance(&self.at[i], &self.at[i - 1]);
            sum[1] += self.seconds[i] - self.seconds[i - 1];
        }
        let speed = |sum: [f64; 2]| (sum[1] > 0.).then(|| sum[0] / sum[1]);
        let (within, across) = (speed(within)?, speed(across)?);
        (across > 1e-6).then(|| within / across)
    }

    /// How far each place is from the smooth way, on one axis.
    pub fn rest(&self, axis: usize) -> Vec<f64> {
        let piece = |piece: Range<usize>| {
            let line: Vec<f64> = self.at[piece.clone()].iter().map(|at| at[axis]).collect();
            rest(&line, &self.seconds[piece])
        };
        self.pieces().into_iter().flat_map(piece).collect()
    }

    /// Where it goes back and forth by at least `least`.
    pub fn trembles(&self, least: f64) -> Vec<Tremble> {
        let mut found: Vec<Tremble> = Vec::new();
        for piece in self.pieces() {
            for axis in 0..N {
                let line: Vec<f64> = self.at[piece.clone()].iter().map(|at| at[axis]).collect();
                let time = &self.seconds[piece.clone()];
                for mut one in trembles(&line, time, least) {
                    one.range = one.range.start + piece.start..one.range.end + piece.start;
                    one.axis = axis;
                    // Two directions of the same trembling are one.
                    let same =
                        found.iter_mut().find(|old| old.range.start < one.range.end && one.range.start < old.range.end);
                    match same {
                        Some(old) => {
                            let range = old.range.start.min(one.range.start)..old.range.end.max(one.range.end);
                            // The stronger one is what somebody sees.
                            if one.size > old.size {
                                *old = one;
                            }
                            old.range = range;
                        }
                        None => found.push(one),
                    }
                }
            }
        }
        found.sort_by_key(|one| one.range.start);
        found
    }

    /// For a path with one place in each tick: where it goes `least` further than in the ticks around.
    pub fn jumps(&self, least: f64) -> Vec<Jump> {
        let mut found = Vec::new();
        for piece in self.pieces() {
            let steps: Vec<[f64; N]> = piece
                .clone()
                .skip(1)
                .map(|i| std::array::from_fn(|axis| self.at[i][axis] - self.at[i - 1][axis]))
                .collect();
            // Of the last one nobody knows whether it goes on like that.
            for i in 1..steps.len().saturating_sub(1) {
                let size = distance(&steps[i], &steps[i - 1]).min(distance(&steps[i], &steps[i + 1]));
                // Who falls to the ground stops in the middle of a tick. That step is one between the two around it.
                let far = |i: usize| length(steps[i].iter().copied());
                if far(i) <= far(i - 1).max(far(i + 1)) {
                    continue;
                }
                let near = steps[i.saturating_sub(3)..i].iter().chain(steps[i + 1..].iter().take(3));
                let usual = middle(near.map(|step| length(step.iter().copied())).collect());
                if size >= least && size > 2. * usual {
                    found.push(Jump { index: piece.start + i + 1, size });
                }
            }
        }
        found
    }
}

/// The nearest curve through the places around each one. At the ends it has fewer of them.
fn smooth(line: &[f64], half: usize) -> Vec<f64> {
    let one = |i: usize| {
        let m = i.min(line.len() - 1 - i).min(half) as i64;
        if m < 2 {
            return line[i];
        }
        // The middle of the parabola that fits best (Savitzky and Golay).
        let n = m as f64;
        let all = (2. * n - 1.) * (2. * n + 1.) * (2. * n + 3.);
        let weight = |j: i64| 3. * (3. * n * n + 3. * n - 1. - 5. * (j * j) as f64) / all;
        (-m..=m).map(|j| weight(j) * line[(i as i64 + j) as usize]).sum()
    };
    (0..line.len()).map(one).collect()
}

/// What is left of a line when the smooth one is taken away.
fn rest(line: &[f64], seconds: &[f64]) -> Vec<f64> {
    let gap = middle(seconds.windows(2).map(|w| w[1] - w[0]).collect());
    if line.len() < 8 || gap <= 0. {
        return vec![0.; line.len()];
    }
    let half = ((SMOOTH * 0.5 / gap).round() as usize).max(2);
    smooth(line, half).iter().zip(line).map(|(smooth, own)| own - smooth).collect()
}

fn trembles(line: &[f64], seconds: &[f64], least: f64) -> Vec<Tremble> {
    let rest = rest(line, seconds);
    if rest.is_empty() {
        return Vec::new();
    }
    // The ends of the swings, each at least `least` away from the one before.
    let mut ends: Vec<(usize, f64)> = Vec::new();
    let (mut low, mut high) = ((0, rest[0]), (0, rest[0]));
    let mut up = None;
    for (i, &value) in rest.iter().enumerate() {
        if value < low.1 {
            low = (i, value);
        }
        if value > high.1 {
            high = (i, value);
        }
        if up != Some(false) && value <= high.1 - least {
            ends.push(high);
            (up, low) = (Some(false), (i, value));
        } else if up != Some(true) && value >= low.1 + least {
            ends.push(low);
            (up, high) = (Some(true), (i, value));
        }
    }
    let mut found = Vec::new();
    let mut from = 0;
    for i in 1..=ends.len() {
        let goes_on = i < ends.len() && seconds[ends[i].0] - seconds[ends[i - 1].0] <= SWING;
        if goes_on {
            continue;
        }
        let run = &ends[from..i];
        from = i;
        if run.len() <= SWINGS {
            continue;
        }
        let sizes: Vec<f64> = run.windows(2).map(|w| (w[1].1 - w[0].1).abs()).collect();
        let part = sizes.len() / 3;
        let (first, last) = (middle(sizes[..part].to_vec()), middle(sizes[sizes.len() - part..].to_vec()));
        let range = run[0].0..run[run.len() - 1].0 + 1;
        let lasts = seconds[range.end - 1] - seconds[range.start];
        let swing = lasts / sizes.len() as f64;
        found.push(Tremble { range, axis: 0, size: middle(sizes), swing, fades: lasts < 2. && last < first * 0.6 });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(rate: f64, count: usize, place: impl Fn(f64) -> f64) -> Path<1> {
        let mut path = Path::default();
        for i in 0..count {
            let seconds = (i as f64 + 0.5) / rate;
            path.push(seconds, (seconds * 60.) as u64, [place(seconds)], false);
        }
        path
    }

    #[test]
    fn what_people_do_is_no_trembling() {
        let walks = |t: f64| 300. * (t - 0.3).max(0.) - 300. * (t - 1.4).max(0.);
        let jumps = |t: f64| {
            let t = t % 0.7;
            900. * t - 0.5 * 2600. * t * t
        };
        let nods = |t: f64| 200. * t + 6. * (t * std::f64::consts::TAU * 4.).sin();
        for (name, place) in [("walks", &walks as &dyn Fn(f64) -> f64), ("jumps", &jumps), ("nods", &nods)] {
            for rate in [60., 120., 144.] {
                assert_eq!(path(rate, 2 * rate as usize, place).trembles(1.), [], "{name} at {rate}");
            }
        }
    }

    #[test]
    fn steps_of_the_ticks_and_a_shaking_are_told_apart() {
        let steps = path(144., 288, |t| (t * 60.).floor() * 6.);
        let found = steps.trembles(1.);
        assert!(found.len() == 1 && !found[0].fades && found[0].size > 1.5, "{found:?}");
        assert_eq!(steps.between_ticks(0..288), Some(0.));
        let even = path(144., 288, |t| t * 360.);
        assert!((even.between_ticks(0..288).unwrap() - 1.).abs() < 1e-6);
        let shakes = path(144., 288, |t| 20. * (1. - t).max(0.).powi(2) * (t * 100.).sin());
        let found = shakes.trembles(1.);
        assert!(found.len() == 1 && found[0].fades, "{found:?}");
    }

    #[test]
    fn only_a_leap_of_one_tick_is_a_jump() {
        let leaps = path(60., 60, |t| 120. * t + if t > 0.5 { 30. } else { 0. });
        let found = leaps.jumps(8.);
        assert!(found.len() == 1 && (found[0].size - 30.).abs() < 1e-6, "{found:?}");
        // Somebody starts to run, and stops.
        assert_eq!(path(60., 60, |t| 600. * (t - 0.4).clamp(0., 0.3)).jumps(8.), []);
        // Somebody who begins just above the ground falls for three ticks, and the last one ends there.
        assert_eq!(path(60., 60, |t| (300. - 2400. * t).max(180.) + 5. * t).jumps(8.), []);
        // Put somewhere on purpose.
        let mut cut = path(60., 60, |t| if t > 0.5 { 500. } else { 0. });
        cut.breaks[30] = true;
        assert_eq!(cut.jumps(8.), []);
    }
}
