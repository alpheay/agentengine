//! The bones of a model and the poses they can take.
use crate::space::By;
use crate::space::{self, between, join, mix, times, turn};
use agentengine_assets::Model;
use agentengine_core::{Basis, Quat, Transform3D, Vec3};
use agentengine_reflect::closest;
use std::collections::BTreeMap;

/// A node of a model. Every node counts as a bone, so rigid parts and mounts can move and carry things too.
#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    /// Unique in its skeleton.
    pub name: String,
    /// Always comes before its children.
    pub parent: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
    /// How the model stands without any animation.
    pub rest: Pose,
    names: BTreeMap<String, usize>,
}

/// Where a bone is, relative to its parent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Local {
    pub fn matrix(&self) -> Transform3D {
        let Quat { x, y, z, w } = self.rotation;
        let s = self.scale;
        let row = |a: f32, b: f32, c: f32| Vec3::new(a * s.x, b * s.y, c * s.z);
        Transform3D {
            basis: Basis {
                rows: [
                    row(1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)),
                    row(2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)),
                    row(2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)),
                ],
            },
            origin: self.position,
        }
    }

    fn of(matrix: &Transform3D) -> Self {
        Self {
            position: matrix.origin,
            rotation: space::unit(matrix.basis.get_rotation_quaternion()),
            scale: matrix.basis.get_scale(),
        }
    }
}

/// Where every bone is relative to its parent, and how strong each morph target is.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub bones: Vec<Local>,
    pub morphs: Vec<f32>,
}

/// How much a layer counts at each bone, from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask(pub Vec<f32>);

impl Pose {
    /// Go part of the way to another pose. With 1 this becomes the other.
    pub fn blend(&mut self, other: &Self, weight: f32) {
        self.blend_with(other, |_| weight, weight);
    }

    /// The same for some bones only. Morph targets belong to the head, so they follow if any bone does.
    pub fn blend_masked(&mut self, other: &Self, weight: f32, mask: &Mask) {
        self.blend_with(other, |bone| weight * mask.0.get(bone).copied().unwrap_or(0.0), weight);
    }

    fn blend_with(&mut self, other: &Self, weight: impl Fn(usize) -> f32, morphs: f32) {
        for (i, (a, b)) in self.bones.iter_mut().zip(&other.bones).enumerate() {
            let w = weight(i);
            if w >= 1.0 {
                *a = *b;
            } else if w > 0.0 {
                a.position = mix(a.position, b.position, w);
                a.rotation = between(a.rotation, b.rotation, w);
                a.scale = mix(a.scale, b.scale, w);
            }
        }
        for (a, b) in self.morphs.iter_mut().zip(&other.morphs) {
            *a += (b - *a) * morphs;
        }
    }

    /// Put the difference between two poses on top of this one, such as a recoil or a breath.
    pub fn add(&mut self, from: &Self, to: &Self, weight: f32, mask: Option<&Mask>) {
        for (i, (own, (from, to))) in self.bones.iter_mut().zip(from.bones.iter().zip(&to.bones)).enumerate() {
            let w = weight * mask.map_or(1.0, |mask| mask.0.get(i).copied().unwrap_or(0.0));
            if w <= 0.0 {
                continue;
            }
            let change = space::conjugate(from.rotation) * to.rotation;
            own.rotation = space::unit(own.rotation * between(Quat::IDENTITY, change, w));
            own.position += (to.position - from.position).by(w);
            own.scale += (to.scale - from.scale).by(w);
        }
        for (own, (from, to)) in self.morphs.iter_mut().zip(from.morphs.iter().zip(&to.morphs)) {
            *own += (to - from) * weight;
        }
    }

    /// Where every bone is in the space of the model.
    pub fn places(&self, skeleton: &Skeleton) -> Vec<Transform3D> {
        let mut places: Vec<Transform3D> = Vec::with_capacity(self.bones.len());
        for (bone, local) in skeleton.bones.iter().zip(&self.bones) {
            let own = local.matrix();
            places.push(bone.parent.map_or(own, |parent| join(&places[parent], &own)));
        }
        places
    }

    /// Where one bone is in the space of the model.
    pub fn place(&self, skeleton: &Skeleton, bone: usize) -> Transform3D {
        let mut place = self.bones[bone].matrix();
        let mut above = skeleton.bones[bone].parent;
        while let Some(parent) = above {
            place = join(&self.bones[parent].matrix(), &place);
            above = skeleton.bones[parent].parent;
        }
        place
    }

    /// The rotation of a bone in the space of the model, without scale.
    pub(crate) fn heading(&self, skeleton: &Skeleton, bone: Option<usize>) -> Quat {
        let mut turned = Quat::IDENTITY;
        let mut at = bone;
        while let Some(bone) = at {
            turned = self.bones[bone].rotation * turned;
            at = skeleton.bones[bone].parent;
        }
        space::unit(turned)
    }

    /// Turn a bone, and all below it, by a rotation given in the space of the model.
    pub fn turn_bone(&mut self, skeleton: &Skeleton, bone: usize, by: Quat) {
        let parent = self.heading(skeleton, skeleton.bones[bone].parent);
        let own = &mut self.bones[bone].rotation;
        *own = space::unit(space::conjugate(parent) * by * parent * *own);
    }

    /// Bend the two bones above `end` so that it comes to a point in the space of the model. `bend` is the
    /// direction into which the elbow or knee points. Without it, it bends the way it does already.
    pub fn reach(&mut self, skeleton: &Skeleton, end: usize, target: Vec3, bend: Option<Vec3>) {
        crate::ik::limb(skeleton, end, target, bend, 1.0, self);
    }

    /// The position of a bone in the space of the model.
    pub(crate) fn position(&self, skeleton: &Skeleton, bone: usize) -> Vec3 {
        let mut at = self.bones[bone].position;
        let mut above = skeleton.bones[bone].parent;
        while let Some(parent) = above {
            let local = &self.bones[parent];
            at = turn(local.rotation, times(local.scale, at)) + local.position;
            above = skeleton.bones[parent].parent;
        }
        at
    }
}

impl Skeleton {
    pub fn of(model: &Model) -> Self {
        let mut names = BTreeMap::new();
        let mut bones: Vec<Bone> = Vec::with_capacity(model.nodes.len());
        for (i, node) in model.nodes.iter().enumerate() {
            let plain = if node.name.is_empty() { format!("node{i}") } else { node.name.clone() };
            let mut name = plain.clone();
            let mut again = 2;
            while names.contains_key(&name) {
                name = format!("{plain}-{again}");
                again += 1;
            }
            names.insert(name.clone(), i);
            bones.push(Bone { name, parent: node.parent.map(|parent| parent as usize) });
        }
        let rest = Pose {
            bones: model.nodes.iter().map(|node| Local::of(&node.transform)).collect(),
            morphs: model.morphs.iter().flat_map(|morph| morph.weights.iter().copied()).collect(),
        };
        Self { bones, rest, names }
    }

    pub fn len(&self) -> usize {
        self.bones.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bones.is_empty()
    }

    /// The bone with this name. Prefixes such as `mixamorig:`, and capitals, `_`, `.` or spaces, may differ.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.names.get(name).copied().or_else(|| {
            let plain = plain(name);
            self.bones.iter().position(|bone| crate::skeleton::plain(&bone.name) == plain)
        })
    }

    /// What to say about a name that is not a bone.
    pub fn advice(&self, name: &str) -> String {
        closest(name, self.bones.iter().map(|bone| &*bone.name))
    }

    pub fn is_below(&self, bone: usize, above: usize) -> bool {
        let mut at = Some(bone);
        while let Some(own) = at {
            if own == above {
                return true;
            }
            at = self.bones[own].parent;
        }
        false
    }

    /// The bones with these names and everything below them. A name with `!` in front takes a part out
    /// again. The error is a name that is no bone.
    pub fn mask<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Result<Mask, &'a str> {
        let mut mask = Mask(vec![0.0; self.len()]);
        for name in names {
            let (bone, weight) = name.strip_prefix('!').map_or((name, 1.0), |name| (name, 0.0));
            let top = self.find(bone).ok_or(bone)?;
            (0..self.len()).filter(|bone| self.is_below(*bone, top)).for_each(|bone| mask.0[bone] = weight);
        }
        Ok(mask)
    }

    /// The bones of a mask that hang on one that is not in it.
    pub(crate) fn tops(&self, mask: &Mask) -> Vec<usize> {
        let counts = |bone: &usize| mask.0[*bone] > 0.0;
        (0..self.len())
            .filter(counts)
            .filter(|bone| !self.bones[*bone].parent.is_some_and(|above| counts(&above)))
            .collect()
    }

    /// The way along the ground that a body looks at rest, from its left and right side. `None` if the names of the
    /// bones do not tell the sides.
    pub fn facing(&self) -> Option<Vec3> {
        // Left, up and forward: with left at -X, forward is -Z.
        crate::retarget::left(self).map(|left| Vec3::UP.cross(left).by(-1.0))
    }

    /// Each bone that has this one as parent.
    pub fn children(&self, bone: usize) -> impl Iterator<Item = usize> + '_ {
        (bone + 1..self.len()).filter(move |child| self.bones[*child].parent == Some(bone))
    }
}

/// A name without what tools add to it: `mixamorig:LeftArm` and `left_arm` are the same.
pub(crate) fn plain(name: &str) -> String {
    let name = name.rsplit([':', '|']).next().unwrap_or(name);
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
