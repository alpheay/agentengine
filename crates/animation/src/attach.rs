//! Things that a figure carries.
use crate::Animator;
use crate::animator::Grip;
use crate::library::Library;
use crate::retarget;
use crate::skeleton::Skeleton;
use crate::space::{self, By, times};
use crate::value::Names;
use agentengine_core::{Basis, Fault, Quat, Result, Vec3};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::{Entity, Transform, World};
use std::collections::BTreeMap;

/// Keeps a child of a figure at one of its bones, such as a sword in the hand. [`crate::animate`] writes the
/// [`Transform`] of the child in each step.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Attached {
    /// A hand without a slot of its own takes `handslot.r` and `handslot.l` too: there, a sword lies as in the hand of a
    /// figure that has one.
    pub bone: String,
    /// In the space of the bone.
    pub position: Vec3,
    pub rotation: Quat,
    /// The bone of the other hand, which holds on to the thing too: `second = "hand.l"` for a long axe.
    #[reflect(added)]
    pub second: String,
    /// Where it holds, in the space of the thing.
    #[reflect(added)]
    pub second_at: Vec3,
    /// As large as `build` makes the bone, for a hat or eyes. Otherwise a thing keeps its size, as a sword does.
    #[reflect(added)]
    pub grows: bool,
    /// Something to wear can be made for one figure and still fit others: `fits` is how high the head of that figure is
    /// above its bone, or for other bones how wide its shoulders are. On any other it gets the size of theirs. Its Z is
    /// the way that the figure looks then, however the bone lies.
    #[reflect(added, min = 0)]
    pub fits: f32,
}

impl Default for Attached {
    fn default() -> Self {
        Self {
            bone: String::new(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            second: String::new(),
            second_at: Vec3::ZERO,
            grows: false,
            fits: 0.,
        }
    }
}
impl Attached {
    /// Whether a model has something on which this can hang.
    pub fn hangs_on(&self, skeleton: &Skeleton) -> bool {
        seat(skeleton, &self.bone, self.fits).is_some()
    }
}

/// How something hangs on a bone.
struct Seat {
    bone: usize,
    /// In the space of the bone.
    at: Vec3,
    turn: Quat,
    size: f32,
}

fn seat(skeleton: &Skeleton, name: &str, fits: f32) -> Option<Seat> {
    let rest = &skeleton.rest;
    let turned = |bone: usize, x: Vec3, y: Vec3, z: Vec3| {
        let basis = Basis { rows: [Vec3::new(x.x, y.x, z.x), Vec3::new(x.y, y.y, z.y), Vec3::new(x.z, y.z, z.z)] };
        space::unit(space::conjugate(rest.heading(skeleton, Some(bone))) * basis.get_rotation_quaternion())
    };
    // Where the figure looks, and what is on its left.
    let left = || retarget::left(skeleton).unwrap_or(Vec3::LEFT);
    if let Some(bone) = skeleton.find(name) {
        if fits <= 0. {
            return Some(Seat { bone, at: Vec3::ZERO, turn: Quat::IDENTITY, size: 1. });
        }
        let ahead = left().cross(Vec3::UP);
        let turn = turned(bone, left(), Vec3::UP, ahead);
        let size = width(skeleton, bone).map_or(1., |own| own / fits);
        return Some(Seat { bone, at: Vec3::ZERO, turn, size });
    }
    let side = match crate::skeleton::plain(name).as_str() {
        "handslotl" => 0,
        "handslotr" => 1,
        _ => return None,
    };
    let bone = retarget::part(skeleton, "hand", Some(side))?;
    let arm = rest.position(skeleton, bone) - rest.position(skeleton, skeleton.bones[bone].parent?);
    let long = space::length(arm);
    // Across the palm, a bit before the wrist: X goes out to the right, and Y ahead when the arms are spread.
    let out = space::direction(arm, Vec3::RIGHT);
    let x = if side == 0 { out.by(-1.) } else { out };
    let ahead = left().cross(Vec3::UP);
    let y = space::direction(ahead - x.by(space::dot(ahead, x)), Vec3::FORWARD);
    let z = x.cross(y);
    let at = out.by(0.3 * long) - z.by(0.1 * long);
    let at = space::turn(space::conjugate(rest.heading(skeleton, Some(bone))), at);
    Some(Seat { bone, at, turn: turned(bone, x, y, z), size: 1. })
}

/// How high a head is above its bone, and for other bones how far the arms are from each other.
fn width(skeleton: &Skeleton, bone: usize) -> Option<f32> {
    let place = |bone: usize| skeleton.rest.position(skeleton, bone);
    if Some(bone) != retarget::part(skeleton, "head", None) {
        let arm = |side: usize| retarget::part(skeleton, "upper_arm", Some(side)).map(place);
        return Some(space::length(arm(0)? - arm(1)?));
    }
    // Many files have a bone at the top. Without it a neck speaks for the head of a grown person, and none for a head
    // that is as large as those for which such things are made.
    let top = skeleton.children(bone).map(|top| place(top).y - place(bone).y).find(|high| *high > 0.01);
    top.or_else(|| retarget::part(skeleton, "neck", None).map(|_| place(bone).y * 0.14))
}

/// Lies between a bone and a point of what it is a part of: the string of a bow, the arrow on it, a rein. It begins at
/// the bone and looks to the point. [`crate::animate`] writes its [`Transform`] in each step.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Spans {
    /// Of the figure that it belongs to, or that holds what it is a part of.
    pub bone: String,
    /// Where it begins there, in the space of the bone.
    pub at: Vec3,
    /// Where it ends, in the space of what it is a part of.
    pub to: Vec3,
    /// It begins at the bone during these states of the figure, or windows of its clips: `["aim", "string"]`. Empty is
    /// always.
    pub during: Names,
    /// Where it begins at other times, in the space of `to`. Without it the thing is `hidden` then.
    pub rest: Option<Vec3>,
    /// A model of 1 metre to the front, -Z, becomes as long as it has to be.
    pub stretches: bool,
}

impl Spans {
    /// The figure to whose bone it goes: the next one above it.
    pub fn figure(world: &World, thing: Entity) -> Option<Entity> {
        std::iter::successors(world.parent(thing), |above| world.parent(*above)).find(|one| world.has::<Animator>(*one))
    }
    /// Whether it begins at the bone at the moment.
    pub fn is_on(&self, world: &World, thing: Entity) -> bool {
        let animator = Self::figure(world, thing).and_then(|figure| world.get::<Animator>(figure));
        animator.is_some_and(|own| self.during.0.is_empty() || self.during.0.iter().any(|name| own.does(name)))
    }
}

/// Put an entity into the hand of a figure, or onto another bone:
/// `attach_to_bone(&mut world, sword, player, "hand.r")?`. It becomes a child of the figure.
pub fn attach_to_bone(world: &mut World, thing: Entity, figure: Entity, bone: &str) -> Result<()> {
    if !world.has::<Animator>(figure) {
        let cause = format!("`{}` has no animator", world.label(figure));
        return Err(Fault::new(cause).fix("insert `Animator::new(model)` first"));
    }
    world.attach(thing, Some(figure))?;
    if !world.has::<Transform>(thing) {
        world.insert(thing, Transform::default());
    }
    world.insert(thing, Attached { bone: bone.into(), ..Attached::default() });
    Ok(())
}

/// Let the other hands hold on, and let go of what is gone. Before the poses are made.
pub(crate) fn hold(world: &mut World, library: &Library) {
    let mut wanted: BTreeMap<Entity, Vec<(String, Grip)>> = BTreeMap::new();
    for (thing, attached) in world.all::<Attached>().filter(|(_, attached)| !attached.second.is_empty()) {
        let Some(figure) = world.parent(thing) else { continue };
        let size = world.get::<Transform>(thing).map_or(Vec3::ONE, |place| place.scale);
        let at = attached.position + space::turn(attached.rotation, times(attached.second_at, size));
        // A hand without a slot stands for it.
        let rig = world.get::<Animator>(figure).and_then(|animator| library.rig(&animator.model));
        let stands = |name: &str| {
            let skeleton = &rig.as_ref()?.skeleton;
            if skeleton.find(name).is_some() {
                return None;
            }
            seat(skeleton, name, 0.).map(|seat| (skeleton.bones[seat.bone].name.clone(), seat))
        };
        let (on, at) = match stands(&attached.bone) {
            Some((name, seat)) => (name, seat.at + space::turn(seat.turn, at)),
            None => (attached.bone.clone(), at),
        };
        let second = stands(&attached.second).map_or_else(|| attached.second.clone(), |(name, _)| name);
        wanted.entry(figure).or_default().push((second, Grip { on, at, weight: 1.0, ..Grip::default() }));
    }
    let holding = world.all::<Animator>().filter(|(_, animator)| !animator.grips.is_empty()).map(|(figure, _)| figure);
    let figures: std::collections::BTreeSet<Entity> = holding.chain(wanted.keys().copied()).collect();
    for figure in figures {
        let own = wanted.remove(&figure).unwrap_or_default();
        let Some(animator) = world.get_mut::<Animator>(figure) else { continue };
        for (bone, grip) in animator.grips.iter_mut() {
            if !own.iter().any(|(second, _)| second == bone) {
                grip.weight = 0.0;
            }
        }
        for (second, grip) in own {
            let now = animator.grips.get(&second).map_or(0.0, |known| known.now);
            animator.grips.insert(second, Grip { now, ..grip });
        }
    }
}

/// Move everything that is attached to where its bone is now.
pub(crate) fn follow(world: &mut World, library: &Library) {
    let mut poses = BTreeMap::new();
    for thing in world.having::<&Attached>() {
        let Some(figure) = world.parent(thing) else { continue };
        let Some(skeleton) = world.get::<Animator>(figure).and_then(|a| library.rig(&a.model)) else { continue };
        let skeleton = &skeleton.skeleton;
        let Some(attached) = world.get::<Attached>(thing) else { continue };
        let pose = poses.entry(figure).or_insert_with(|| library.pose(world, figure));
        let (Some(pose), Some(seat)) = (pose, seat(skeleton, &attached.bone, attached.fits)) else { continue };
        let (bone, own) = (seat.bone, seat.turn * attached.rotation);
        let at = seat.at + space::turn(seat.turn, attached.position.by(seat.size));
        let heading = pose.heading(skeleton, Some(bone));
        let mut position = pose.position(skeleton, bone) + space::turn(heading, at);
        let rotation = space::unit(heading * own);
        let mut scale = (attached.fits > 0.).then(|| Vec3::ONE.by(seat.size));
        if attached.grows {
            let (now, rest) = (pose.place(skeleton, bone).basis, skeleton.rest.place(skeleton, bone).basis);
            let size = |axis: Vec3| {
                let axis = space::turn(own, axis);
                seat.size * space::length(now * axis) / space::length(rest * axis).max(1e-6)
            };
            scale = Some(Vec3::new(size(Vec3::RIGHT), size(Vec3::UP), size(Vec3::BACK)));
            position = pose.position(skeleton, bone) + now * at;
        }
        // One from a scene file does not say a place, since the bone gives it.
        let mut place = world.get::<Transform>(thing).copied().unwrap_or_default();
        (place.position, place.rotation, place.scale) = (position, rotation, scale.unwrap_or(place.scale));
        match world.get_mut::<Transform>(thing) {
            Some(known) => *known = place,
            None => drop(world.insert(thing, place)),
        }
    }
}

/// Lay everything that [`Spans`] between its two ends, after what it is a part of has its place.
pub(crate) fn span(world: &mut World, library: &Library) {
    if world.first::<Spans>().is_none() {
        return;
    }
    let mut poses = BTreeMap::new();
    for thing in world.having::<&Spans>() {
        let Some(own) = world.get::<Spans>(thing).cloned() else { continue };
        let hand = Spans::figure(world, thing).filter(|_| own.is_on(world, thing)).and_then(|figure| {
            let rig = library.rig(&world.get::<Animator>(figure)?.model)?;
            let pose = poses.entry(figure).or_insert_with(|| library.pose(world, figure)).as_ref()?;
            let bone = rig.skeleton.find(&own.bone)?;
            let heading = pose.heading(&rig.skeleton, Some(bone));
            let mut at = pose.position(&rig.skeleton, bone) + space::turn(heading, own.at);
            // From the figure down to what the thing is a part of.
            let mut above: Vec<Entity> = std::iter::successors(world.parent(thing), |one| world.parent(*one))
                .take_while(|one| *one != figure)
                .collect();
            while let Some(one) = above.pop() {
                let place = world.get::<Transform>(one).copied().unwrap_or_default();
                at = place.matrix().affine_inverse() * at;
            }
            Some(at)
        });
        let Some(from) = hand.or(own.rest) else { continue };
        let way = own.to - from;
        let mut place = world.get::<Transform>(thing).copied().unwrap_or_default();
        place.position = from;
        place.rotation = space::turn_to(Vec3::FORWARD, space::direction(way, Vec3::FORWARD));
        if own.stretches {
            place.scale.z = space::length(way).max(1e-3);
        }
        match world.get_mut::<Transform>(thing) {
            Some(known) => *known = place,
            None => drop(world.insert(thing, place)),
        }
    }
}
