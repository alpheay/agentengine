//! Recorded movements.
use crate::skeleton::{Pose, Skeleton};
use crate::space::{By, between, mix, unit};
use agentengine_assets::{Interpolation, Model, Path};
use agentengine_core::{Quat, Vec3, math::real};
use std::sync::Arc;

/// A recorded movement of the bones of one skeleton. It begins at 0 even if its file did not.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    /// In seconds.
    pub length: f32,
    /// Sorted by time.
    pub events: Vec<Event>,
    /// Every skeleton that plays this clip has the same ones.
    keys: Arc<Keys>,
    /// How another skeleton than that of the keys uses them.
    seat: Option<Arc<Seat>>,
}

/// The numbers of a clip.
#[derive(Clone, Debug, Default, PartialEq)]
struct Keys {
    /// The times that several tracks share.
    times: Vec<Vec<f32>>,
    /// Sorted by their times.
    tracks: Vec<Track>,
    values: Vec<f32>,
}

/// How a skeleton uses the keys of another one with the same bones, perhaps of other lengths.
#[derive(Debug, PartialEq)]
pub(crate) struct Seat {
    /// For each bone of the keys the one that it moves here.
    pub bones: Vec<Option<usize>>,
    /// For each bone of the keys where it rests there and here. Empty if that is the same.
    pub rests: Vec<(Vec3, Vec3)>,
    /// How much larger a way is here.
    pub size: f32,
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
            length: (animation.length - start).max(0.0),
            events: animation
                .events
                .iter()
                .map(|e| Event { time: (e.time - start).max(0.0), name: e.name.clone() })
                .collect(),
            ..Self::empty(&animation.name, 0.0)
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
        Arc::make_mut(&mut clip.keys).tracks.sort_by_key(|track| track.times);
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
        let keys = Arc::make_mut(&mut self.keys);
        let known = keys.times.iter().position(|known| *known == times);
        let times = known.unwrap_or_else(|| {
            keys.times.push(times);
            keys.times.len() - 1
        });
        let first = keys.values.len();
        keys.values.extend(values);
        keys.tracks.push(Track { times, target, path, interpolation, first, width });
    }

    /// The same keys for another skeleton. Morph targets stay behind.
    pub(crate) fn seated(&self, seat: &Arc<Seat>) -> Self {
        Self { seat: Some(seat.clone()), ..self.clone() }
    }

    pub(crate) fn empty(name: &str, length: f32) -> Self {
        Self { name: name.into(), length, events: Vec::new(), keys: Arc::default(), seat: None }
    }

    /// The bone that a track moves here. Morph targets belong to the model of the keys.
    fn bone(&self, track: &Track) -> Option<usize> {
        match &self.seat {
            _ if track.path == Path::Weights => None,
            None => Some(track.target),
            Some(seat) => seat.bones.get(track.target).copied().flatten(),
        }
    }

    /// Put the bones that this clip moves where they are at a time. Others stay as they are, so begin with
    /// [`Skeleton::rest`]. A time outside of the clip gives its first or last pose.
    pub fn sample(&self, time: f32, pose: &mut Pose) {
        let mut found = (usize::MAX, 0, 0.0, 0.0);
        for track in &self.keys.tracks {
            if found.0 != track.times {
                let times = &self.keys.times[track.times];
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
            for k in 0..if self.seat.is_none() { width } else { 0 } {
                if let Some(weight) = pose.morphs.get_mut(track.target + k) {
                    *weight = self.number(track, i, part, step, k);
                }
            }
            return;
        }
        let Some(bone) = self.bone(track).and_then(|bone| pose.bones.get_mut(bone)) else { return };
        let values = &self.keys.values;
        let at = |i: usize| track.first + i * width;
        let vector = |i: usize| {
            let v = &values[at(i)..at(i) + 3];
            Vec3::new(v[0], v[1], v[2])
        };
        match (track.path, track.interpolation) {
            (Path::Rotation, Interpolation::Cubic) => {
                let [x, y, z, w] = std::array::from_fn(|k| self.number(track, i, part, step, k));
                bone.rotation = unit(Quat::new(x, y, z, w));
            }
            (Path::Rotation, kind) => {
                let turn = |i: usize| {
                    let q = &values[at(i)..at(i) + 4];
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
                if path == Path::Scale {
                    bone.scale = value;
                    return;
                }
                bone.position =
                    match self.seat.as_ref().and_then(|seat| Some((seat.rests.get(track.target)?, seat.size))) {
                        Some(((there, here), size)) => *here + (value - *there).by(size),
                        None => value,
                    };
            }
        }
    }

    /// One number of a value, for tracks where that is quick enough.
    fn number(&self, track: &Track, i: usize, t: f32, step: f32, k: usize) -> f32 {
        let width = track.width;
        match track.interpolation {
            Interpolation::Cubic => {
                let at = |i: usize, part: usize| self.keys.values[track.first + (i * 3 + part) * width + k];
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
                let at = |i: usize| self.keys.values[track.first + i * width + k];
                if t == 0.0 || kind == Interpolation::Step { at(i) } else { at(i) + (at(i + 1) - at(i)) * t }
            }
        }
    }

    /// Whether the clip moves this bone.
    pub fn moves(&self, bone: usize) -> bool {
        self.keys.tracks.iter().any(|track| self.bone(track) == Some(bone))
    }

    /// The bone that carries the figure: of those whose position changes the one with the most below it.
    pub(crate) fn carrier(&self, skeleton: &Skeleton) -> Option<usize> {
        let moving = self.keys.tracks.iter().filter(|track| track.path == Path::Translation);
        let moving = moving.filter(|track| self.keys.times[track.times].len() > 1).filter_map(|track| self.bone(track));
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
        let Keys { times, tracks, .. } = &*self.keys;
        (tracks.len(), tracks.iter().map(|track| times[track.times].len()).sum())
    }

    /// The times of all its keys, sorted, each once.
    pub fn times(&self) -> Vec<f32> {
        let mut all: Vec<f32> = self.keys.times.iter().flatten().copied().collect();
        all.sort_by(f32::total_cmp);
        all.dedup();
        all
    }

    /// Whether another clip has the very same keys in memory.
    pub fn shares_keys_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.keys, &other.keys)
    }

    /// The bytes of its keys, and a number that is the same for all clips that share them.
    pub(crate) fn memory(&self) -> (usize, usize) {
        let Keys { times, tracks, values } = &*self.keys;
        let numbers = values.capacity() + times.iter().map(Vec::capacity).sum::<usize>();
        (Arc::as_ptr(&self.keys) as usize, 4 * numbers + tracks.capacity() * size_of::<Track>())
    }
}
