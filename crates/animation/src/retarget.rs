//! Clips of one skeleton for another one.
use crate::clip::Clip;
use crate::rig::{Rig, side};
use crate::skeleton::{Skeleton, plain};
use crate::space::By;
use crate::space::{self, conjugate, direction, turn, turn_to};
use agentengine_assets::{Interpolation, Path};
use agentengine_core::math::real;
use agentengine_core::{Fault, Quat, Result, Vec3};

/// Keys per second of a clip that had to be made again.
const RATE: f32 = 30.0;

/// All clips of `from` for the skeleton of `to`.
pub(crate) fn clips(from: &Rig, to: &Rig) -> Result<Vec<Clip>> {
    let pairs = pairs(&from.skeleton, &to.skeleton);
    let mapped = pairs.iter().flatten().count();
    let moved = |bone: usize| from.clips.iter().any(|clip| clip.moves(bone));
    if mapped == 0 || !(0..from.skeleton.len()).any(|bone| moved(bone) && pairs.contains(&Some(bone))) {
        let names: Vec<&str> = from.skeleton.bones.iter().take(8).map(|bone| &*bone.name).collect();
        return Err(Fault::new(format!("none of its moving bones is in the other model: {}, ...", names.join(", ")))
            .fix("rename the bones so that both models use the same names"));
    }
    if same(&from.skeleton, &to.skeleton, &pairs, moved) {
        let place = |bone: usize| pairs.iter().position(|source| *source == Some(bone));
        return Ok(from.clips.iter().map(|clip| clip.moved_to(place)).collect());
    }
    let fit = Fit::new(&from.skeleton, &to.skeleton, pairs);
    Ok(from.clips.iter().map(|clip| fit.remake(clip)).collect())
}

/// For each bone of `to` the one of `from` that does the same.
fn pairs(from: &Skeleton, to: &Skeleton) -> Vec<Option<usize>> {
    let mut found: Vec<Option<usize>> = to.bones.iter().map(|bone| from.find(&bone.name)).collect();
    // Other tools have other words for the same parts of a body.
    for (i, bone) in to.bones.iter().enumerate() {
        let Some(role) = role(&bone.name).filter(|_| found[i].is_none()) else { continue };
        let same =
            (0..from.len()).find(|k| self::role(&from.bones[*k].name) == Some(role) && !found.contains(&Some(*k)));
        found[i] = same;
    }
    found
}

/// The part of a body that a bone is, and its side.
fn role(name: &str) -> Option<(&'static str, Option<usize>)> {
    let side = side(name);
    let mut name = plain(name);
    for word in ["left", "right"] {
        name = name.replace(word, "");
    }
    // `thigh.l` has become `thighl`.
    if side.is_some() && name.len() > 2 {
        name = name.strip_suffix(['l', 'r']).filter(|short| known(short).is_some()).unwrap_or(&name).to_owned();
        name = name.strip_prefix(['l', 'r']).filter(|short| known(short).is_some()).unwrap_or(&name).to_owned();
    }
    Some((known(&name)?, side))
}

fn known(name: &str) -> Option<&'static str> {
    Some(match name {
        "hips" | "hip" | "pelvis" => "hips",
        "spine" | "spine01" | "spine0" | "abdomen" => "spine",
        "chest" | "spine1" | "spine2" | "spine02" | "spine03" | "upperchest" | "torso" => "chest",
        "neck" | "neck01" => "neck",
        "head" => "head",
        "shoulder" | "clavicle" | "collar" => "shoulder",
        "arm" | "upperarm" | "uparm" => "upper_arm",
        "forearm" | "lowerarm" | "lowarm" => "forearm",
        "hand" | "wrist" => "hand",
        "upleg" | "thigh" | "upperleg" => "thigh",
        "leg" | "shin" | "calf" | "lowerleg" | "lowleg" => "shin",
        "foot" | "ankle" => "foot",
        "toebase" | "toe" | "toes" | "ball" => "toe",
        _ => return None,
    })
}

/// Whether both skeletons are the same as far as the clips touch them.
fn same(from: &Skeleton, to: &Skeleton, pairs: &[Option<usize>], moved: impl Fn(usize) -> bool) -> bool {
    (0..from.len()).filter(|bone| moved(*bone)).all(|bone| {
        let Some(target) = pairs.iter().position(|source| *source == Some(bone)) else { return false };
        let (a, b) = (&from.rest.bones[bone], &to.rest.bones[target]);
        let turned = space::dot(axis(a.rotation), axis(b.rotation)) + a.rotation.w * b.rotation.w;
        let above = from.bones[bone].parent.map(|parent| pairs.iter().position(|source| *source == Some(parent)));
        let size = space::length(a.position).max(1e-3);
        above.unwrap_or(None) == to.bones[target].parent
            && turned.abs() > 0.9999
            && space::length(a.position - b.position) < 0.01 * size
            && space::length(a.scale - b.scale) < 0.01
    })
}

fn axis(q: Quat) -> Vec3 {
    Vec3::new(q.x, q.y, q.z)
}

/// How two bodies with other proportions and another pose at rest belong together.
struct Fit<'a> {
    from: &'a Skeleton,
    to: &'a Skeleton,
    pairs: Vec<Option<usize>>,
    /// Turns the source to look the same way as the target.
    facing: Quat,
    /// Rest rotations in the space of the model. Those of the target are bent into the pose of the source.
    from_rest: Vec<Quat>,
    to_rest: Vec<Quat>,
    /// The bone that is moved, not only turned, and how much larger the target is.
    hips: Option<(usize, f32)>,
}

impl<'a> Fit<'a> {
    fn new(from: &'a Skeleton, to: &'a Skeleton, pairs: Vec<Option<usize>>) -> Self {
        let facing = match (left(from), left(to)) {
            (Some(a), Some(b)) => {
                let angle = real::atan2f(a.z, a.x) - real::atan2f(b.z, b.x);
                Quat::from_axis_angle(Vec3::UP, angle.into())
            }
            _ => Quat::IDENTITY,
        };
        let from_rest = headings(from);
        let mut to_rest = headings(to);
        let mut bends = vec![Quat::IDENTITY; to.len()];
        for bone in 0..to.len() {
            let above = to.bones[bone].parent.map_or(Quat::IDENTITY, |parent| bends[parent]);
            let mut below = to.children(bone).filter(|child| pairs[*child].is_some());
            bends[bone] = match (pairs[bone], below.next(), below.next()) {
                (Some(source), Some(child), None) => {
                    let way = |skeleton: &Skeleton, a: usize, b: usize| {
                        skeleton.rest.position(skeleton, b) - skeleton.rest.position(skeleton, a)
                    };
                    let source = pairs[child].map_or(Vec3::ZERO, |child| turn(facing, way(from, source, child)));
                    turn_to(way(to, bone, child), source)
                }
                // A hand goes with its arm. Hips and chests are the same everywhere.
                (Some(_), None, _) => above,
                _ => Quat::IDENTITY,
            };
            to_rest[bone] = bends[bone] * to_rest[bone];
        }
        // The highest pair of bones in the body.
        let hips =
            (0..to.len()).find(|bone| pairs[*bone].is_some_and(|source| from.rest.position(from, source).y > 0.0));
        let hips = hips.and_then(|bone| {
            let (a, b) = (from.rest.position(from, pairs[bone]?).y, to.rest.position(to, bone).y);
            Some((bone, if a > 1e-3 && b > 1e-3 { b / a } else { 1.0 }))
        });
        Self { from, to, pairs, facing, from_rest, to_rest, hips }
    }

    fn remake(&self, clip: &Clip) -> Clip {
        let keys = (clip.length * RATE).ceil().max(1.0) as usize;
        let times: Vec<f32> = (0..=keys).map(|i| clip.length * i as f32 / keys as f32).collect();
        let mut turns = vec![Vec::with_capacity(4 * times.len()); self.to.len()];
        let mut ways = Vec::with_capacity(3 * times.len());
        let mut pose = self.from.rest.clone();
        let mut placed = self.to.rest.clone();
        for time in &times {
            clip.sample(*time, &mut pose);
            let now: Vec<Quat> = (0..self.from.len()).map(|bone| pose.heading(self.from, Some(bone))).collect();
            let mut done: Vec<Quat> = Vec::with_capacity(self.to.len());
            for (bone, turns) in turns.iter_mut().enumerate() {
                let above = self.to.bones[bone].parent.map_or(Quat::IDENTITY, |parent| done[parent]);
                let own = match self.pairs[bone] {
                    Some(source) => {
                        let change = now[source] * conjugate(self.from_rest[source]);
                        self.facing * change * conjugate(self.facing) * self.to_rest[bone]
                    }
                    None => above * self.to.rest.bones[bone].rotation,
                };
                let own = space::unit(own);
                let local = space::unit(conjugate(above) * own);
                placed.bones[bone].rotation = local;
                turns.extend([local.x, local.y, local.z, local.w]);
                done.push(own);
            }
            if let Some((bone, size)) = self.hips {
                let source = self.pairs[bone].unwrap_or(0);
                let way = pose.position(self.from, source) - self.from.rest.position(self.from, source);
                let at = self.to.rest.position(self.to, bone) + turn(self.facing, way).by(size);
                let above = self.to.bones[bone].parent.map(|parent| placed.place(self.to, parent));
                let at = above.map_or(at, |above| above.affine_inverse() * at);
                ways.extend([at.x, at.y, at.z]);
            }
        }
        let mut made = Clip::empty(&clip.name, clip.length);
        made.events.clone_from(&clip.events);
        for (bone, turns) in turns.iter().enumerate().filter(|(bone, _)| self.pairs[*bone].is_some()) {
            made.push(times.clone(), bone, Path::Rotation, Interpolation::Linear, turns, 4);
        }
        if let Some((bone, _)) = self.hips {
            made.push(times, bone, Path::Translation, Interpolation::Linear, &ways, 3);
        }
        made
    }
}

fn headings(skeleton: &Skeleton) -> Vec<Quat> {
    (0..skeleton.len()).map(|bone| skeleton.rest.heading(skeleton, Some(bone))).collect()
}

/// The way to the left of a body, along the ground.
pub(crate) fn left(skeleton: &Skeleton) -> Option<Vec3> {
    let part = |wanted: &str, side: usize| {
        (0..skeleton.len()).find(|bone| role(&skeleton.bones[*bone].name) == Some((wanted, Some(side))))
    };
    let both =
        ["thigh", "upper_arm", "foot", "shoulder", "hand"].iter().find_map(|name| part(name, 0).zip(part(name, 1)));
    let (a, b) = both?;
    let mut way = skeleton.rest.position(skeleton, a) - skeleton.rest.position(skeleton, b);
    way.y = 0.0;
    (space::length(way) > 1e-4).then(|| direction(way, Vec3::LEFT))
}

#[test]
fn bodies_of_other_tools_are_understood() {
    for (theirs, ours) in [
        ("mixamorig:LeftUpLeg", "thigh.l"),
        ("mixamorig:LeftLeg", "shin.l"),
        ("mixamorig:RightArm", "upper_arm.r"),
        ("mixamorig:RightForeArm", "forearm.r"),
        ("mixamorig:Spine2", "chest"),
        ("clavicle_l", "shoulder.l"),
        ("calf_r", "shin.r"),
        ("ball_l", "toe.l"),
        ("pelvis", "hips"),
        ("LeftToeBase", "toe.l"),
    ] {
        assert!(role(theirs).is_some());
        assert_eq!(role(theirs), role(ours), "{theirs}");
    }
    assert_eq!(role("sword"), None);
}
