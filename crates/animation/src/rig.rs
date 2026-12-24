//! A model as far as movement is concerned: skeleton, clips, and what can be learned from them.
use crate::clip::{Clip, Travel};
use crate::skeleton::{Pose, Skeleton, plain};
use crate::space::{self, join};
use agentengine_assets::{Joint, Model};
use agentengine_core::{Transform3D, Vec3};

/// The skeleton of a model and the clips that it can play.
#[derive(Clone, Debug)]
pub struct Rig {
    pub skeleton: Skeleton,
    pub clips: Vec<Clip>,
    pub(crate) facts: Vec<Facts>,
    /// The two ankles, left and right, if it has feet.
    pub(crate) feet: Option<[Foot; 2]>,
    joints: Vec<Joint>,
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
            skeleton: Skeleton::of(model),
            clips: Vec::new(),
            facts: Vec::new(),
            feet: None,
            joints: model.joints(),
        };
        rig.feet = feet(&rig.skeleton);
        Clip::of(model).into_iter().for_each(|clip| rig.add_clip(clip));
        rig
    }

    /// Add a clip for this skeleton. One with the same name is replaced.
    pub fn add_clip(&mut self, clip: Clip) {
        let facts = self.learn(&clip);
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
        self.find_clip(name).map(|i| &self.clips[i])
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

    fn learn(&self, clip: &Clip) -> Facts {
        let travel = clip.travel(&self.skeleton);
        let gait = is_gait(&clip.name);
        let speed = space::length(travel.distance) / clip.length.max(1e-3);
        let pace = if speed > 0.0 { Some(speed) } else { self.pace(clip) };
        Facts { travel, carrier: clip.carrier(&self.skeleton), pace: pace.filter(|_| gait), gait }
    }

    /// How fast the ground moves below the feet of a clip that walks in place.
    fn pace(&self, clip: &Clip) -> Option<f32> {
        const STEPS: usize = 96;
        let feet = self.feet.filter(|_| clip.length > 0.0)?;
        let step = clip.length / STEPS as f32;
        let mut speeds = Vec::new();
        let mut pose = self.skeleton.rest.clone();
        let mut path = [const { Vec::new() }; 2];
        for i in 0..=STEPS {
            clip.sample(step * i as f32, &mut pose);
            for (path, foot) in path.iter_mut().zip(feet) {
                path.push(pose.position(&self.skeleton, foot.toe));
            }
        }
        for path in &path {
            let low = path.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            let high = path.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
            let near = low + (high - low) * 0.12;
            let on_ground = path.windows(2).filter(|w| w[0].y <= near && w[1].y <= near);
            speeds.extend(on_ground.map(|w| space::length(Vec3::new(w[1].x - w[0].x, 0.0, w[1].z - w[0].z)) / step));
        }
        speeds.sort_by(f32::total_cmp);
        speeds.get(speeds.len() / 2).copied().filter(|speed| *speed > 0.05)
    }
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

/// The feet by their names.
fn feet(skeleton: &Skeleton) -> Option<[Foot; 2]> {
    let mut found = [None; 2];
    for (i, bone) in skeleton.bones.iter().enumerate() {
        let name = plain(&bone.name);
        let is_foot = (name.contains("foot") || name.contains("ankle")) && !name.contains("ik");
        // A leg has a shin and a thigh above.
        let has_leg = bone.parent.and_then(|shin| skeleton.bones[shin].parent).is_some();
        if let Some(side) = side(&bone.name).filter(|_| is_foot && has_leg) {
            found[side] = found[side].or(Some(i));
        }
    }
    let foot = |ankle: usize| {
        let toe = skeleton.children(ankle).find(|child| {
            let name = plain(&skeleton.bones[*child].name);
            name.contains("toe") || name.contains("ball")
        });
        Foot { ankle, toe: toe.unwrap_or(ankle) }
    };
    Some([foot(found[0]?), foot(found[1]?)])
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
