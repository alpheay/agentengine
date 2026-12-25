//! A model as far as movement is concerned: skeleton, clips, and what can be learned from them.
use crate::clip::{Clip, Travel};
use crate::skeleton::{Pose, Skeleton, plain};
use crate::space::{self, By, join};
use agentengine_assets::{Joint, Model};
use agentengine_core::math::real;
use agentengine_core::{Transform3D, Vec3};
use std::sync::Arc;

/// The skeleton of a model and the clips that it can play. A copy shares both.
#[derive(Clone, Debug)]
pub struct Rig {
    pub skeleton: Arc<Skeleton>,
    pub clips: Vec<Arc<Clip>>,
    pub(crate) facts: Vec<Facts>,
    /// The two ankles, left and right, if it has feet.
    pub(crate) feet: Option<[Foot; 2]>,
    /// The other two of somebody who goes on four, such as `forefoot.l` and `forefoot.r` beside `foot.l` and `foot.r`.
    pub(crate) others: Option<[Foot; 2]>,
    pub(crate) joints: Arc<[Joint]>,
}

/// What the keys of a clip tell.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Facts {
    pub travel: Travel,
    /// The bone that travels.
    pub carrier: Option<usize>,
    /// Metres per second, in the units of the model.
    pub pace: Option<f32>,
    /// Walking, running and the like.
    pub gait: bool,
}

/// A leg, from the hip down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Foot {
    pub ankle: usize,
    /// What touches the ground last: the toes, or the ankle itself.
    pub toe: usize,
}

/// What a renderer needs to draw a figure: a matrix for each of [`Model::joints`], and the weight of each
/// morph target.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub matrices: Vec<Transform3D>,
    pub morphs: Vec<f32>,
}

impl Rig {
    pub fn of(model: &Model) -> Self {
        let mut rig = Self {
            skeleton: Arc::new(Skeleton::of(model)),
            clips: Vec::new(),
            facts: Vec::new(),
            feet: None,
            others: None,
            joints: model.joints().into(),
        };
        [rig.feet, rig.others] = feet(&rig.skeleton);
        Clip::of(model).into_iter().for_each(|clip| rig.add_clip(clip));
        rig
    }

    /// Two feet or four, the left one of a pair before the right one.
    pub(crate) fn all_feet(&self) -> impl Iterator<Item = Foot> + '_ {
        self.feet.into_iter().chain(self.others.filter(|_| self.feet.is_some())).flatten()
    }

    /// Add a clip for this skeleton. One with the same name is replaced.
    pub fn add_clip(&mut self, clip: Clip) {
        let facts = self.learn(&clip);
        self.put(Arc::new(clip), facts);
    }

    pub(crate) fn put(&mut self, clip: Arc<Clip>, facts: Facts) {
        if let Some(i) = self.clips.iter().position(|known| known.name == clip.name) {
            (self.clips[i], self.facts[i]) = (clip, facts);
        } else {
            self.clips.push(clip);
            self.facts.push(facts);
        }
    }

    /// The clip with this name. Capitals, `_` and what a tool puts before `|` may differ.
    pub fn find_clip(&self, name: &str) -> Option<usize> {
        self.clips.iter().position(|clip| clip.name == name).or_else(|| {
            let wanted = plain(name);
            self.clips.iter().position(|clip| plain(&clip.name) == wanted)
        })
    }

    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.find_clip(name).map(|i| &*self.clips[i])
    }

    /// The pose of a clip at a time in seconds.
    pub fn sample(&self, clip: &Clip, time: f32) -> Pose {
        let mut pose = self.skeleton.rest.clone();
        clip.sample(time, &mut pose);
        pose
    }

    /// What to draw for a pose.
    pub fn show(&self, pose: &Pose) -> Shown {
        let places = pose.places(&self.skeleton);
        let matrix = |joint: &Joint| join(&places[joint.node as usize], &joint.inverse_bind);
        Shown { matrices: self.joints.iter().map(matrix).collect(), morphs: pose.morphs.clone() }
    }

    pub(crate) fn learn(&self, clip: &Clip) -> Facts {
        let travel = clip.travel(&self.skeleton);
        let gait = is_gait(&clip.name);
        let speed = space::length(travel.distance) / clip.length.max(1e-3);
        let pace = match speed {
            _ if !gait => None,
            speed if speed > 0.0 => Some(speed),
            _ => self.measure(clip),
        };
        Facts { travel, carrier: clip.carrier(&self.skeleton), pace, gait }
    }

    /// The speed over the ground that suits a clip, in the units of the model per second, if it walks or runs.
    pub fn pace(&self, clip: &str) -> Option<f32> {
        self.facts[self.find_clip(clip)?].pace
    }

    /// When a foot comes down in a clip, in seconds: the left one, and the right one.
    pub fn steps(&self, clip: &Clip) -> [Vec<f32>; 2] {
        let step = clip.length / STEPS as f32;
        self.toes(clip).unwrap_or_default().map(|path| {
            let near = near_ground(&path);
            let high = path.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
            // A foot that trembles near the ground has not been lifted. The clip begins again after its end, so the
            // first round only tells where the foot is.
            let (mut lifted, mut steps) = (false, Vec::new());
            for i in 0..2 * STEPS {
                let y = path.get(i % STEPS).map_or(near, |p| p.y);
                if y <= near {
                    if lifted && i >= STEPS {
                        steps.push(step * (i - STEPS) as f32);
                    }
                    lifted = false;
                } else if y > near + (high - near) * 0.25 {
                    lifted = true;
                }
            }
            steps
        })
    }

    /// The part of a clip, from 0 to 1, at which the left foot carries the body: the middle of the time in which it is
    /// low and moves against `way`.
    pub(crate) fn stance(&self, clip: &Clip, way: Vec3) -> f64 {
        let Some([left, _]) = self.toes(clip) else { return 0.0 };
        let way = space::direction(way, Vec3::ZERO);
        let low = left.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let high = left.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let (mut x, mut y) = (0.0, 0.0);
        for (i, w) in left.windows(2).enumerate() {
            let against = space::dot(w[0] - w[1], way).max(0.0);
            let deep = 1.0 - ((w[0].y - low) / (high - low).max(1e-6)).min(1.0);
            let weight = f64::from(against * deep * deep * deep);
            // The clip is a circle, and so is its middle.
            let angle = std::f64::consts::TAU * (i as f64 + 0.5) / STEPS as f64;
            x += weight * real::cos(angle);
            y += weight * real::sin(angle);
        }
        (real::atan2(y, x) / std::f64::consts::TAU).rem_euclid(1.0)
    }

    /// The ways of both toes, in even steps.
    fn toes(&self, clip: &Clip) -> Option<[Vec<Vec3>; 2]> {
        let feet = self.feet.filter(|_| clip.length > 0.0)?;
        let step = clip.length / STEPS as f32;
        let mut pose = self.skeleton.rest.clone();
        let mut path = [const { Vec::new() }; 2];
        for i in 0..=STEPS {
            clip.sample(step * i as f32, &mut pose);
            for (path, foot) in path.iter_mut().zip(feet) {
                path.push(pose.position(&self.skeleton, foot.toe));
            }
        }
        Some(path)
    }

    /// How a clip walks over the ground, in the units of the model per second: the way opposite to that of the feet
    /// that stand. `None` if it does not walk.
    pub(crate) fn way(&self, clip: &Clip) -> Option<Vec3> {
        let travel = clip.travel(&self.skeleton).distance;
        let length = clip.length.max(1e-3);
        if space::length(travel) / length > 0.05 {
            return Some(travel.by(1.0 / length));
        }
        let step = clip.length / STEPS as f32;
        let mut ways = [const { Vec::new() }; 2];
        for path in &self.toes(clip)? {
            let near = near_ground(path);
            for w in path.windows(2).filter(|w| w[0].y <= near && w[1].y <= near) {
                ways[0].push((w[0].x - w[1].x) / step);
                ways[1].push((w[0].z - w[1].z) / step);
            }
        }
        let [x, z] = ways.map(|mut all| {
            all.sort_by(f32::total_cmp);
            all.get(all.len() / 2).copied().unwrap_or(0.0)
        });
        let way = Vec3::new(x, 0.0, z);
        (space::length(way) > 0.05).then_some(way)
    }

    /// How fast the ground moves below the feet of a clip that walks in place.
    fn measure(&self, clip: &Clip) -> Option<f32> {
        let step = clip.length / STEPS as f32;
        let mut speeds = Vec::new();
        for path in &self.toes(clip)? {
            let near = near_ground(path);
            let on_ground = path.windows(2).filter(|w| w[0].y <= near && w[1].y <= near);
            speeds.extend(on_ground.map(|w| space::length(Vec3::new(w[1].x - w[0].x, 0.0, w[1].z - w[0].z)) / step));
        }
        speeds.sort_by(f32::total_cmp);
        speeds.get(speeds.len() / 2).copied().filter(|speed| *speed > 0.05)
    }
}

/// How many moments of a clip are looked at to learn what its feet do.
const STEPS: usize = 96;

/// Below this height a toe is on the ground.
fn near_ground(path: &[Vec3]) -> f32 {
    let low = path.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let high = path.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
    low + (high - low) * 0.12
}

/// Whether the name of a clip says that it goes on foot, so that its steps can run along with others.
fn is_gait(name: &str) -> bool {
    let mut words = vec![String::new()];
    let mut small = false;
    for c in name.chars() {
        if !c.is_alphabetic() || (c.is_uppercase() && small) {
            words.push(String::new());
        }
        small = c.is_lowercase();
        if c.is_alphabetic() {
            words.last_mut().into_iter().for_each(|word| word.extend(c.to_lowercase()));
        }
    }
    let gaits = ["walk", "run", "jog", "sprint", "strafe", "march", "trot", "gallop", "sneak"];
    words.iter().any(|word| gaits.iter().any(|gait| word.starts_with(gait)))
}

/// Which side of the body a bone is on, from its name: `Left`, `_l`, `.L`, `L_`.
pub(crate) fn side(name: &str) -> Option<usize> {
    let name = name.rsplit(':').next().unwrap_or(name);
    let lower = name.to_lowercase();
    let letter = |side: char| {
        let edge = |c: Option<char>| c.is_some_and(|c| !c.is_alphanumeric());
        (lower.ends_with(side) && edge(lower.chars().rev().nth(1)))
            || (lower.starts_with(side) && edge(lower.chars().nth(1)))
            || lower.split(|c: char| !c.is_alphanumeric()).any(|part| part.len() == 1 && part.starts_with(side))
    };
    match (lower.contains("left") || letter('l'), lower.contains("right") || letter('r')) {
        (true, false) => Some(0),
        (false, true) => Some(1),
        _ => None,
    }
}

/// The feet by their names: the first of each side, and the first other pair if one is in front of the other.
fn feet(skeleton: &Skeleton) -> [Option<[Foot; 2]>; 2] {
    let mut found = [const { Vec::new() }; 2];
    for (i, bone) in skeleton.bones.iter().enumerate() {
        let name = plain(&bone.name);
        let is_foot = (name.contains("foot") || name.contains("ankle")) && !name.contains("ik");
        // A leg has a shin and a thigh above.
        let has_leg = bone.parent.and_then(|shin| skeleton.bones[shin].parent).is_some();
        if let Some(side) = side(&bone.name).filter(|_| is_foot && has_leg) {
            found[side].push((i, name.contains("fore") || name.contains("front")));
        }
    }
    let foot = |ankle: usize| {
        let toe = skeleton.children(ankle).find(|child| {
            let name = plain(&skeleton.bones[*child].name);
            name.contains("toe") || name.contains("ball")
        });
        Foot { ankle, toe: toe.unwrap_or(ankle) }
    };
    let [left, right] = found;
    let pair = |fits: &dyn Fn(bool) -> bool| {
        let first = |side: &[(usize, bool)]| side.iter().find(|(_, front)| fits(*front)).map(|(bone, _)| foot(*bone));
        Some([first(&left)?, first(&right)?])
    };
    let first = left.first().zip(right.first()).filter(|(left, right)| left.1 == right.1);
    [pair(&|_| true), first.and_then(|((_, front), _)| pair(&|other| other != *front))]
}

#[test]
fn names_tell_gaits_and_sides() {
    for yes in ["walk", "Armature|Running", "HeroRunFast", "strafe_left", "Slow Jog"] {
        assert!(is_gait(yes), "{yes}");
    }
    for no in ["idle", "grunt", "jump", "drunk_idle", "trunk"] {
        assert!(!is_gait(no), "{no}");
    }
    for (name, expected) in [
        ("mixamorig:LeftFoot", Some(0)),
        ("foot.r", Some(1)),
        ("L_ankle", Some(0)),
        ("Foot_R", Some(1)),
        ("heel", None),
    ] {
        assert_eq!(side(name), expected, "{name}");
    }
}
