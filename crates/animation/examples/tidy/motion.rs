//! Clips with few keys: what no hand and no foot would show is left out.
use crate::body::{Body, Bone};
use agentengine_animation::{Clip, Local, Pose, Rig};
use agentengine_core::{Quat, Transform3D, Vec3};

pub struct Motion {
    pub name: String,
    pub length: f32,
    pub groups: Vec<Group>,
    pub events: Vec<(f32, String)>,
    /// How many keys there were.
    pub before: usize,
}

/// Tracks with the same times.
pub struct Group {
    pub times: Vec<f32>,
    pub tracks: Vec<Track>,
}

pub struct Track {
    pub bone: usize,
    pub ways: Ways,
}

pub enum Ways {
    Turns(Vec<Quat>),
    Places(Vec<Vec3>),
    Sizes(Vec<Vec3>),
}

impl Motion {
    /// Play it from its end to its start.
    pub fn turn_round(&mut self) {
        for group in &mut self.groups {
            // A single key holds for the whole clip.
            if group.times.len() > 1 {
                group.times.reverse();
                group.times.iter_mut().for_each(|time| *time = self.length - *time);
            }
            for track in &mut group.tracks {
                match &mut track.ways {
                    Ways::Turns(list) => list.reverse(),
                    Ways::Places(list) | Ways::Sizes(list) => list.reverse(),
                }
            }
        }
        self.events.iter_mut().for_each(|(time, _)| *time = self.length - *time);
    }

    pub fn keys(&self) -> usize {
        self.groups.iter().map(|group| group.times.len() * group.tracks.len()).sum()
    }
}

/// How far to the side the end of a hand or a head is, in metres. A turn of it is seen there.
const TIP: f32 = 0.1;

/// What one bone does in a clip.
enum Line {
    Turn(Vec<Quat>),
    Place(Vec<Vec3>),
    Size(Vec<Vec3>),
}

struct Lane {
    bone: usize,
    line: Line,
    /// The error that is allowed, in the numbers of the line, for each millimetre at the end of the limb.
    share: f32,
}

/// `from` and `to` cut the clip, in seconds.
pub fn reduce(rig: &Rig, clip: &Clip, body: &Body, [from, to]: [f32; 2], error: f64) -> Motion {
    let times = moments(clip, from, to);
    let poses: Vec<Vec<Local>> = times.iter().map(|time| pose(rig, clip, body, from + time)).collect();
    let exact: Vec<Vec<Vec3>> = poses.iter().map(|pose| points(&body.bones, pose)).collect();
    let lanes = lanes(body, &poses);

    let events = clip.events.iter().filter(|event| (from..=to).contains(&event.time));
    let events = events.map(|event| (event.time - from, event.name.clone())).collect();
    // Keys at the extremes are more, but many bones have them at the same moments.
    let ways = [Line::extremes, Line::far].map(|way| {
        let keys = enough(body, &lanes, &times, &exact, error, way);
        groups(&lanes, keys, &times, &body.bones)
    });
    let size = |groups: &Vec<Group>| -> usize { groups.iter().map(Group::cost).sum() };
    let groups = ways.into_iter().min_by_key(size).unwrap_or_default();
    Motion { name: clip.name.clone(), length: to - from, groups, events, before: clip.size().1 }
}

/// The keys of each line with which no point is further away than `error`.
fn enough(
    body: &Body,
    lanes: &[Lane],
    times: &[f32],
    exact: &[Vec<Vec3>],
    error: f64,
    way: fn(&Line, &[f32], f32) -> Vec<usize>,
) -> Vec<Vec<usize>> {
    // Errors add up along a limb, so what a single bone may do is found by trying.
    let mut part = 0.5f32;
    let mut best: Option<Vec<Vec<usize>>> = None;
    for round in 0..9 {
        let keys: Vec<Vec<usize>> =
            lanes.iter().map(|lane| way(&lane.line, times, lane.share * part * error as f32)).collect();
        let found = worst(body, lanes, &keys, times, exact);
        if found <= error && best.as_ref().is_none_or(|known| count(&keys) <= count(known)) {
            best = Some(keys);
        }
        let aim = (0.9 * error / found.max(error * 0.05)) as f32;
        part *= if round == 0 { aim } else { aim.clamp(0.5, 1.6) };
    }
    best.unwrap_or_else(|| lanes.iter().map(|lane| way(&lane.line, times, 0.0)).collect())
}

fn count(keys: &[Vec<usize>]) -> usize {
    keys.iter().map(Vec::len).sum()
}

/// All times of the clip and enough between them, from 0.
fn moments(clip: &Clip, from: f32, to: f32) -> Vec<f32> {
    let length = to - from;
    let even = (length * 60.0).ceil() as usize;
    let mut times: Vec<f32> = (0..=even).map(|i| length * i as f32 / even.max(1) as f32).collect();
    times.extend(clip.times().iter().map(|time| time - from).filter(|time| *time > 0.0 && *time < length));
    times.sort_by(f32::total_cmp);
    // The own times of the clip are almost those.
    times.dedup_by(|b, a| *b - *a < 1e-4);
    if let Some(last) = times.last_mut().filter(|_| length > 0.0) {
        *last = length;
    }
    times
}

fn pose(rig: &Rig, clip: &Clip, body: &Body, time: f32) -> Vec<Local> {
    let Pose { bones, .. } = rig.sample(clip, time);
    let own = |(old, bone): (&usize, &Bone)| body.place.bone(&bones[*old], bone.parent.is_none());
    body.olds.iter().zip(&body.bones).map(own).collect()
}

/// Where each bone is, and beside those at the end of a limb two points that turn with them.
pub fn points(bones: &[Bone], pose: &[Local]) -> Vec<Vec3> {
    let mut places: Vec<Transform3D> = Vec::with_capacity(bones.len());
    let mut points = Vec::with_capacity(2 * bones.len());
    for (bone, own) in bones.iter().zip(pose) {
        let own = own.matrix();
        places.push(bone.parent.map_or(own, |parent| places[parent] * own));
    }
    for (i, place) in places.iter().enumerate() {
        points.push(place.origin);
        if !bones.iter().any(|bone| bone.parent == Some(i)) {
            let turn = place.basis.get_rotation_quaternion();
            points.extend([Vec3::RIGHT, Vec3::UP].map(|way| place.origin + turn * way * f64::from(TIP)));
        }
    }
    points
}

/// Everything that the bones do, also if it is nothing.
fn lanes(body: &Body, poses: &[Vec<Local>]) -> Vec<Lane> {
    let rest: Vec<Local> = body.bones.iter().map(|bone| bone.rest).collect();
    let points = points(&body.bones, &rest);
    let places: Vec<Vec3> = {
        let ends = |i: usize| !body.bones.iter().any(|bone| bone.parent == Some(i));
        let mut at = 0;
        (0..body.bones.len())
            .map(|i| {
                at += if ends(i) { 3 } else { 1 };
                points[at - if ends(i) { 3 } else { 1 }]
            })
            .collect()
    };
    let mut lanes = Vec::new();
    for bone in 0..body.bones.len() {
        let above = |other: usize| std::iter::successors(Some(other), |bone| body.bones[*bone].parent);
        let below = (0..body.bones.len()).filter(|other| above(*other).any(|b| b == bone));
        let reach = below.map(|other| (places[other] - places[bone]).length() as f32).fold(0.0, f32::max) + TIP;
        let all = poses.iter().map(|pose| pose[bone]);
        lanes.push(Lane { bone, line: Line::Turn(all.clone().map(|l| l.rotation).collect()), share: 1e-3 / reach });
        lanes.push(Lane { bone, line: Line::Place(all.clone().map(|l| l.position).collect()), share: 1e-3 });
        lanes.push(Lane { bone, line: Line::Size(all.map(|l| l.scale).collect()), share: 1e-3 / reach });
    }
    lanes
}

/// The angle between two rotations, exact for small ones.
fn apart(a: Quat, b: Quat) -> f32 {
    let d = a.inverse() * b;
    2.0 * (d.x * d.x + d.y * d.y + d.z * d.z).sqrt()
}

/// As it is kept in the file.
fn rounded(q: Quat) -> Quat {
    let short = |n: f32| (n.clamp(-1.0, 1.0) * 32767.0).round() / 32767.0;
    Quat::new(short(q.x), short(q.y), short(q.z), short(q.w)).normalized()
}

impl Line {
    fn gap(&self, a: usize, b: usize, part: f64, at: usize) -> f32 {
        match self {
            Self::Turn(all) => apart(all[a].slerp(all[b], part), all[at]),
            Self::Place(all) | Self::Size(all) => (all[a].lerp(all[b], part) - all[at]).length() as f32,
        }
    }

    /// Whether the straight way from one key to another is right between them.
    fn fits(&self, times: &[f32], a: usize, b: usize, limit: f32) -> bool {
        let part = |at: usize| f64::from((times[at] - times[a]) / (times[b] - times[a]));
        // The middle is wrong first.
        let from = (a + b) / 2;
        (from..b).chain(a + 1..from).all(|at| self.gap(a, b, part(at), at) <= limit)
    }

    /// A single key is enough for what does not move.
    fn rests(&self, times: &[f32], limit: f32) -> bool {
        (1..times.len()).all(|at| self.gap(0, 0, 0.0, at) <= limit)
    }

    /// Keys where a straight way is wrong the most, until none is.
    fn extremes(&self, times: &[f32], limit: f32) -> Vec<usize> {
        if self.rests(times, limit) {
            return vec![0];
        }
        let mut keys = vec![0, times.len() - 1];
        let mut open = vec![(0, times.len() - 1)];
        while let Some((a, b)) = open.pop() {
            let part = |at: usize| f64::from((times[at] - times[a]) / (times[b] - times[a]));
            let gaps = (a + 1..b).map(|at| (self.gap(a, b, part(at), at), at));
            let (gap, at) = gaps.fold((0.0, 0), |worst, new| if new.0 > worst.0 { new } else { worst });
            if gap > limit {
                keys.push(at);
                open.extend([(a, at), (at, b)]);
            }
        }
        keys.sort_unstable();
        // A place that was needed for its half may be of no use to the whole.
        let mut i = 1;
        while i + 1 < keys.len() {
            if self.fits(times, keys[i - 1], keys[i + 1], limit) {
                keys.remove(i);
            } else {
                i += 1;
            }
        }
        keys
    }

    /// From each key as far as a straight way is right. A few moments behind the first that does not fit are tried
    /// too, because what trembles can come back.
    fn far(&self, times: &[f32], limit: f32) -> Vec<usize> {
        if self.rests(times, limit) {
            return vec![0];
        }
        let last = times.len() - 1;
        let mut keys = vec![0];
        let mut a = 0;
        while a < last {
            let (mut far, mut b) = (a + 1, a + 2);
            while b <= last && b <= far + 4 {
                if self.fits(times, a, b, limit) {
                    far = b;
                }
                b += 1;
            }
            keys.push(far);
            a = far;
        }
        keys
    }
}

/// The largest distance of any point at any moment, in millimetres.
fn worst(body: &Body, lanes: &[Lane], keys: &[Vec<usize>], times: &[f32], exact: &[Vec<Vec3>]) -> f64 {
    let mut widest = 0.0f64;
    let mut pose: Vec<Local> = body.bones.iter().map(|bone| bone.rest).collect();
    for (at, exact) in exact.iter().enumerate() {
        for (lane, keys) in lanes.iter().zip(keys) {
            let next = keys.partition_point(|key| *key <= at);
            let (a, b) = (keys[next - 1], keys.get(next).copied().unwrap_or(keys[next - 1]));
            let part = if a == b { 0.0 } else { f64::from((times[at] - times[a]) / (times[b] - times[a])) };
            let own = &mut pose[lane.bone];
            match &lane.line {
                Line::Turn(all) => own.rotation = rounded(all[a]).slerp(rounded(all[b]), part),
                Line::Place(all) => own.position = all[a].lerp(all[b], part),
                Line::Size(all) => own.scale = all[a].lerp(all[b], part),
            }
        }
        for (a, b) in points(&body.bones, &pose).iter().zip(exact) {
            widest = widest.max((*a - *b).length());
        }
    }
    1000.0 * widest
}

/// The bytes of a list of times in the file, with its description.
const LIST: usize = 110;

impl Group {
    fn cost(&self) -> usize {
        let size = |track: &Track| if matches!(track.ways, Ways::Turns(_)) { 8 } else { 12 };
        LIST + self.times.len() * (4 + self.tracks.iter().map(size).sum::<usize>())
    }
}

/// Tracks that are joined have more keys but only one list of times. What is smaller wins.
fn groups(lanes: &[Lane], keys: Vec<Vec<usize>>, times: &[f32], bones: &[Bone]) -> Vec<Group> {
    // What never leaves the pose at rest needs no track.
    let rests = |lane: &Lane, keys: &[usize]| {
        let rest = &bones[lane.bone].rest;
        keys.len() == 1
            && match &lane.line {
                Line::Turn(all) => apart(all[0], rest.rotation) < 1e-4,
                Line::Place(all) => (all[0] - rest.position).length() < 1e-4,
                Line::Size(all) => (all[0] - rest.scale).length() < 1e-3,
            }
    };
    let mut open: Vec<(Vec<usize>, Vec<&Lane>)> =
        lanes.iter().zip(keys).filter(|(lane, keys)| !rests(lane, keys)).map(|(l, k)| (k, vec![l])).collect();
    if open.iter().all(|(keys, _)| keys.len() == 1) {
        // A clip needs something to move, and its length is that of the longest track.
        let whole = if times.len() > 1 { vec![0, times.len() - 1] } else { vec![0] };
        match open.first_mut() {
            Some((keys, _)) => *keys = whole,
            None => open.extend(lanes.first().map(|lane| (whole, vec![lane]))),
        }
    }
    let size = |lanes: &[&Lane]| -> usize {
        lanes.iter().map(|lane| if matches!(lane.line, Line::Turn(_)) { 8 } else { 12 }).sum()
    };
    let cost = |keys: usize, size: usize| LIST + keys * (4 + size);
    let union = |a: &[usize], b: &[usize]| {
        let mut all: Vec<usize> = a.iter().chain(b).copied().collect();
        all.sort_unstable();
        all.dedup();
        all
    };
    loop {
        let mut best = (0, 0, 0);
        for a in 0..open.len() {
            for b in a + 1..open.len() {
                // Something that does not move stays with its like.
                if (open[a].0.len() == 1) != (open[b].0.len() == 1) {
                    continue;
                }
                let (x, y) = (size(&open[a].1), size(&open[b].1));
                let apart = cost(open[a].0.len(), x) + cost(open[b].0.len(), y);
                let joined = cost(union(&open[a].0, &open[b].0).len(), x + y);
                if apart > joined + best.0 {
                    best = (apart - joined, a, b);
                }
            }
        }
        if best.0 == 0 {
            break;
        }
        let (keys, lanes) = open.swap_remove(best.2);
        open[best.1].0 = union(&open[best.1].0, &keys);
        open[best.1].1.extend(lanes);
    }
    let made = open.into_iter().map(|(keys, lanes)| Group {
        times: keys.iter().map(|key| times[*key]).collect(),
        tracks: lanes
            .into_iter()
            .map(|lane| {
                let ways = match &lane.line {
                    Line::Turn(all) => Ways::Turns(keys.iter().map(|key| all[*key]).collect()),
                    Line::Place(all) => Ways::Places(keys.iter().map(|key| all[*key]).collect()),
                    Line::Size(all) => Ways::Sizes(keys.iter().map(|key| all[*key]).collect()),
                };
                Track { bone: lane.bone, ways }
            })
            .collect(),
    });
    made.collect()
}

#[test]
fn few_keys_are_enough_for_a_line() {
    let times: Vec<f32> = (0..=60).map(|i| i as f32 / 60.0).collect();
    let still = Line::Place(vec![Vec3::UP; 61]);
    let bend = |i: usize| Vec3::new(i as f32, if i < 20 { 0.0 } else { (i - 20) as f32 }, 0.0);
    let bend = Line::Place((0..=60).map(bend).collect());
    let turn = |i: usize| Quat::from_axis_angle(Vec3::UP, i as f64 / 40.0);
    let turn = Line::Turn((0..=60).map(turn).collect());
    for way in [Line::extremes, Line::far] {
        assert_eq!(way(&still, &times, 1e-6), [0]);
        assert_eq!(way(&bend, &times, 1e-3), [0, 20, 60]);
        assert_eq!(way(&turn, &times, 1e-3), [0, 60]);
    }
}
