//! Recorded movements.
use crate::skeleton::{Pose, Skeleton};
use crate::space::{between, mix, unit};
use agentengine_assets::{Interpolation, Model, Path};
use agentengine_core::{Quat, Vec3, math::real};

/// A recorded movement of the bones of one skeleton. It begins at 0 even if its file did not.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    /// In seconds.
    pub length: f32,
    /// Sorted by time.
    pub events: Vec<Event>,
    /// The keys that several tracks share.
    times: Vec<Vec<f32>>,
    /// Sorted by their times.
    tracks: Vec<Track>,
    values: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// In seconds.
    pub time: f32,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Track {
    times: usize,
    /// A bone, or for weights the first morph target.
    target: usize,
    path: Path,
    interpolation: Interpolation,
    /// Where its values begin.
    first: usize,
    /// How many numbers one value has.
    width: usize,
}

/// The events after one time and up to another. With `from > to` the clip has begun again in between.
pub(crate) fn between_times(events: &[Event], from: f32, to: f32) -> impl Iterator<Item = &Event> {
    let wraps = from > to;
    let later = events.iter().filter(move |e| e.time > from && (wraps || e.time <= to));
    later.chain(events.iter().filter(move |e| wraps && e.time <= to))
}

/// How far a clip carries its figure from the start to the end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Travel {
    pub distance: Vec3,
    /// To the left, in radians.
    pub turn: f32,
}

impl Clip {
    /// The clips of a model, for its own skeleton.
    pub fn of(model: &Model) -> Vec<Self> {
        let keys = model.keys();
        model.animations.iter().map(|animation| Self::read(model, animation, &keys)).collect()
    }

    fn read(model: &Model, animation: &agentengine_assets::Animation, keys: &[f32]) -> Self {
        let slice = |first: u32, count: usize| &keys[first as usize..first as usize + count];
        let start = animation.channels.iter().map(|c| keys[c.times as usize]).fold(f32::INFINITY, f32::min);
        let start = if start.is_finite() { start } else { 0.0 };
        let mut clip = Self {
            name: animation.name.clone(),
            length: (animation.length - start).max(0.0),
            events: animation
                .events
                .iter()
                .map(|e| Event { time: (e.time - start).max(0.0), name: e.name.clone() })
                .collect(),
            times: Vec::new(),
            tracks: Vec::new(),
            values: Vec::new(),
        };
        for channel in &animation.channels {
            let (target, width) = match channel.path {
                Path::Rotation => (channel.node as usize, 4),
                Path::Translation | Path::Scale => (channel.node as usize, 3),
                Path::Weights => {
                    let mesh = model.nodes[channel.node as usize].mesh;
                    let before = model.morphs.iter().take_while(|morph| Some(morph.mesh) != mesh);
                    (before.map(|morph| morph.names.len()).sum(), model.targets_of(channel.node))
                }
            };
            let parts = if channel.interpolation == Interpolation::Cubic { 3 } else { 1 };
            let times: Vec<f32> = slice(channel.times, channel.count as usize).iter().map(|t| t - start).collect();
            let values = slice(channel.values, channel.count as usize * width * parts);
            clip.push(times, target, channel.path, channel.interpolation, values, width);
        }
        clip.tracks.sort_by_key(|track| track.times);
        clip
    }

    /// Add a track. One that never changes keeps a single key.
    pub(crate) fn push(
        &mut self,
        mut times: Vec<f32>,
        target: usize,
        path: Path,
        mut interpolation: Interpolation,
        mut values: &[f32],
        width: usize,
    ) {
        let cubic = interpolation == Interpolation::Cubic;
        let same = |row: &[f32]| row.iter().zip(values).all(|(a, b)| (a - b).abs() < 1e-5);
        if !cubic && values.chunks_exact(width).all(same) {
            values = &values[..width];
            times.truncate(1);
            interpolation = Interpolation::Step;
        }
        let known = self.times.iter().position(|known| *known == times);
        let times = known.unwrap_or_else(|| {
            self.times.push(times);
            self.times.len() - 1
        });
        let first = self.values.len();
        self.values.extend(values);
        self.tracks.push(Track { times, target, path, interpolation, first, width });
    }

    /// The same clip for a skeleton with the same bones in other places. Morph targets stay behind.
    pub(crate) fn moved_to(&self, place: impl Fn(usize) -> Option<usize>) -> Self {
        let mut clip = self.clone();
        clip.tracks.retain_mut(|track| {
            let target = place(track.target).filter(|_| track.path != Path::Weights);
            track.target = target.unwrap_or_default();
            target.is_some()
        });
        clip
    }

    pub(crate) fn empty(name: &str, length: f32) -> Self {
        Self {
            name: name.into(),
            length,
            events: Vec::new(),
            times: Vec::new(),
            tracks: Vec::new(),
            values: Vec::new(),
        }
    }

    /// Put the bones that this clip moves where they are at a time. Others stay as they are, so begin with
    /// [`Skeleton::rest`]. A time outside of the clip gives its first or last pose.
    pub fn sample(&self, time: f32, pose: &mut Pose) {
        let mut found = (usize::MAX, 0, 0.0, 0.0);
        for track in &self.tracks {
            if found.0 != track.times {
                let times = &self.times[track.times];
                let next = times.partition_point(|t| *t <= time);
                let (i, part, step) = if next == 0 {
                    (0, 0.0, 0.0)
                } else if next == times.len() {
                    (next - 1, 0.0, 0.0)
                } else {
                    let step = times[next] - times[next - 1];
                    (next - 1, (time - times[next - 1]) / step, step)
                };
                found = (track.times, i, part, step);
            }
            let (_, i, part, step) = found;
            self.apply(track, i, part, step, pose);
        }
    }

    fn apply(&self, track: &Track, i: usize, part: f32, step: f32, pose: &mut Pose) {
        let width = track.width;
        if track.path == Path::Weights {
            for k in 0..width {
                if let Some(weight) = pose.morphs.get_mut(track.target + k) {
                    *weight = self.number(track, i, part, step, k);
                }
            }
            return;
        }
        let Some(bone) = pose.bones.get_mut(track.target) else { return };
        let at = |i: usize| track.first + i * width;
        let vector = |i: usize| {
            let v = &self.values[at(i)..at(i) + 3];
            Vec3::new(v[0], v[1], v[2])
        };
        match (track.path, track.interpolation) {
            (Path::Rotation, Interpolation::Cubic) => {
                let [x, y, z, w] = std::array::from_fn(|k| self.number(track, i, part, step, k));
                bone.rotation = unit(Quat::new(x, y, z, w));
            }
            (Path::Rotation, kind) => {
                let turn = |i: usize| {
                    let q = &self.values[at(i)..at(i) + 4];
                    Quat::new(q[0], q[1], q[2], q[3])
                };
                bone.rotation = if part == 0.0 || kind == Interpolation::Step {
                    unit(turn(i))
                } else {
                    between(turn(i), turn(i + 1), part)
                };
            }
            (path, kind) => {
                let value = if kind == Interpolation::Cubic {
                    let [x, y, z] = std::array::from_fn(|k| self.number(track, i, part, step, k));
                    Vec3::new(x, y, z)
                } else if part == 0.0 || kind == Interpolation::Step {
                    vector(i)
                } else {
                    mix(vector(i), vector(i + 1), part)
                };
                if path == Path::Scale { bone.scale = value } else { bone.position = value }
            }
        }
    }

    /// One number of a value, for tracks where that is quick enough.
    fn number(&self, track: &Track, i: usize, t: f32, step: f32, k: usize) -> f32 {
        let width = track.width;
        match track.interpolation {
            Interpolation::Cubic => {
                let at = |i: usize, part: usize| self.values[track.first + (i * 3 + part) * width + k];
                if t == 0.0 {
                    return at(i, 1);
                }
                let (t2, t3) = (t * t, t * t * t);
                (2.0 * t3 - 3.0 * t2 + 1.0) * at(i, 1)
                    + step * (t3 - 2.0 * t2 + t) * at(i, 2)
                    + (3.0 * t2 - 2.0 * t3) * at(i + 1, 1)
                    + step * (t3 - t2) * at(i + 1, 0)
            }
            kind => {
                let at = |i: usize| self.values[track.first + i * width + k];
                if t == 0.0 || kind == Interpolation::Step { at(i) } else { at(i) + (at(i + 1) - at(i)) * t }
            }
        }
    }

    /// Whether the clip moves this bone.
    pub fn moves(&self, bone: usize) -> bool {
        self.tracks.iter().any(|track| track.target == bone && track.path != Path::Weights)
    }

    /// The bone that carries the figure: of those whose position changes the one with the most below it.
    pub(crate) fn carrier(&self, skeleton: &Skeleton) -> Option<usize> {
        let moving = self.tracks.iter().filter(|track| track.path == Path::Translation);
        let moving = moving.filter(|track| self.times[track.times].len() > 1).map(|track| track.target);
        let size = |bone: usize| (bone..skeleton.len()).filter(|other| skeleton.is_below(*other, bone)).count();
        moving.max_by_key(|bone| (size(*bone), std::cmp::Reverse(*bone)))
    }

    /// How far the clip carries its figure along the ground.
    pub(crate) fn travel(&self, skeleton: &Skeleton) -> Travel {
        let Some(bone) = self.carrier(skeleton) else { return Travel::default() };
        let (mut first, mut last) = (skeleton.rest.clone(), skeleton.rest.clone());
        self.sample(0.0, &mut first);
        self.sample(self.length, &mut last);
        let mut distance = last.position(skeleton, bone) - first.position(skeleton, bone);
        distance.y = 0.0;
        // The turn about the upright axis that is part of the whole turn.
        let from = first.heading(skeleton, Some(bone));
        let whole = unit(last.heading(skeleton, Some(bone)) * crate::space::conjugate(from));
        let mut turn = 2.0 * real::atan2f(whole.y, whole.w);
        if turn > std::f32::consts::PI {
            turn -= std::f32::consts::TAU;
        } else if turn < -std::f32::consts::PI {
            turn += std::f32::consts::TAU;
        }
        // What is less than a hand's breadth or five degrees is a clip that does not close, not a journey.
        if crate::space::length(distance) < 0.1 {
            distance = Vec3::ZERO;
        }
        Travel { distance, turn: if turn.abs() < 0.09 { 0.0 } else { turn } }
    }

    /// How many tracks and keys it has, for a description.
    pub fn size(&self) -> (usize, usize) {
        (self.tracks.len(), self.tracks.iter().map(|track| self.times[track.times].len()).sum())
    }
}
