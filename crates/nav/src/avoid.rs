//! How walkers get past each other.
//!
//! This is ORCA (van den Berg, Guy, Lin and Manocha, 2011). Each neighbour and each wall forbids one half of all
//! velocities, and the one nearest to what the walker wants is taken from the rest. Two walkers share the work of
//! getting out of the way, so that neither of them has to guess what the other one does.
use agentengine_core::Vec2;

/// Velocities on the left of a line are allowed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    point: Vec2,
    along: Vec2,
}

/// Somebody in the way, as seen from the walker.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Other {
    /// From the walker to it.
    pub way: Vec2,
    /// How fast the walker comes nearer: its velocity minus that of the other.
    pub closing: Vec2,
    /// Both radii.
    pub radius: f64,
    /// The part of the work that is left to the walker. The other one does the rest.
    pub share: f64,
}

fn cross(a: Vec2, b: Vec2) -> f64 {
    a.x() * b.y() - a.y() * b.x()
}
/// A quarter turn to the left.
fn left(v: Vec2) -> Vec2 {
    Vec2::new(-v.y, v.x)
}
/// Below this, two lines count as parallel, and lengths as nothing.
const TINY: f64 = 1e-6;

impl Line {
    /// A wall that is `gap` away. `away` points from it to the walker.
    pub fn wall(away: Vec2, gap: f64, seconds: f64) -> Self {
        Self { point: away * (-gap / seconds), along: -left(away) }
    }

    /// `velocity` is that of the walker. For the next `horizon` seconds the two will not touch, and if they do now,
    /// they are apart in `seconds`.
    pub fn other(other: &Other, velocity: Vec2, horizon: f64, seconds: f64) -> Self {
        let Other { way, closing, radius, share } = *other;
        let far = way.length_squared();
        let (change, along);
        if far > radius * radius {
            // The forbidden velocities are a cone with a round tip.
            let from_tip = closing - way / horizon;
            let length = from_tip.length_squared();
            let toward = from_tip.dot(way);
            if toward < 0. && toward * toward > radius * radius * length {
                // The tip is nearest.
                let length = length.sqrt();
                let out = from_tip / length;
                along = -left(out);
                change = out * (radius / horizon - length);
            } else {
                let leg = (far - radius * radius).sqrt();
                let turned = |sign: f64| (way * leg + left(way) * (radius * sign)) / far;
                along = if cross(way, from_tip) > 0. { turned(1.) } else { -turned(-1.) };
                change = along * closing.dot(along) - closing;
            }
        } else {
            let from_tip = closing - way / seconds;
            let length = from_tip.length();
            let out = if length > TINY { from_tip / length } else { Vec2::new(1., 0.) };
            along = -left(out);
            change = out * (radius / seconds - length);
        }
        Self { point: velocity + change * share, along }
    }

    /// How far a velocity is on the wrong side. Negative is right.
    fn wrong(&self, velocity: Vec2) -> f64 {
        cross(self.along, self.point - velocity)
    }
}

/// What to look for: the velocity nearest to a point, or the farthest one in a direction.
#[derive(Clone, Copy)]
enum Aim {
    Near(Vec2),
    Far(Vec2),
}

/// The best velocity on line `i` that all lines before it allow.
fn on_line(lines: &[Line], i: usize, most: f64, aim: Aim) -> Option<Vec2> {
    let Line { point, along } = lines[i];
    let middle = point.dot(along);
    let room = middle * middle + most * most - point.length_squared();
    if room.is_nan() || room < 0. {
        return None;
    }
    let room = room.sqrt();
    let (mut low, mut high) = (-middle - room, -middle + room);
    for other in &lines[..i] {
        let slope = cross(along, other.along);
        let far = cross(other.along, point - other.point);
        if slope.abs() <= TINY {
            if far < 0. {
                return None;
            }
            continue;
        }
        let at = far / slope;
        if slope >= 0. {
            high = high.min(at)
        } else {
            low = low.max(at)
        }
        if low > high {
            return None;
        }
    }
    let at = match aim {
        Aim::Near(point_) => along.dot(point_ - point).clamp(low, high),
        Aim::Far(way) => {
            if way.dot(along) > 0. {
                high
            } else {
                low
            }
        }
    };
    Some(point + along * at)
}

/// The best velocity that is allowed. If there is none: the number of the line that made it impossible, with the
/// best one for those before.
fn on_plane(lines: &[Line], most: f64, aim: Aim) -> Result<Vec2, (usize, Vec2)> {
    let mut best = match aim {
        Aim::Near(point) => point.limit_length(most),
        Aim::Far(way) => way * most,
    };
    for i in 0..lines.len() {
        if lines[i].wrong(best) > 0. {
            best = on_line(lines, i, most, aim).ok_or((i, best))?;
        }
    }
    Ok(best)
}

/// The allowed velocity nearest to the wanted one and not faster than `most`. The first `walls` lines are never
/// crossed. If the others leave nothing, they are crossed as little as possible.
pub(crate) fn choose(lines: &[Line], walls: usize, wanted: Vec2, most: f64) -> Vec2 {
    let (begin, mut best) = match on_plane(lines, most, Aim::Near(wanted)) {
        Ok(best) => return best,
        Err(failed) => failed,
    };
    let mut worst = 0.;
    let mut between = Vec::with_capacity(lines.len());
    for i in begin.max(walls)..lines.len() {
        let line = lines[i];
        if line.wrong(best) <= worst {
            continue;
        }
        // Where this line and one before are crossed by the same amount.
        between.clear();
        between.extend_from_slice(&lines[..walls]);
        for other in &lines[walls..i] {
            let slope = cross(line.along, other.along);
            let point = if slope.abs() <= TINY {
                if line.along.dot(other.along) > 0. {
                    continue;
                }
                (line.point + other.point) * 0.5
            } else {
                line.point + line.along * (cross(other.along, line.point - other.point) / slope)
            };
            let along = (other.along - line.along).normalized();
            between.push(Line { point, along });
        }
        // Only rounding makes this fail, and then the last one is good enough.
        if let Ok(found) = on_plane(&between, most, Aim::Far(left(line.along))) {
            best = found;
        }
        worst = line.wrong(best);
    }
    best
}
