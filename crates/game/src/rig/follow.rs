//! One tick of a rig.
use super::pose::{Blend, Pose, angles, rotation, smooth, spring, spring3};
#[cfg(feature = "physics")]
use super::walls::{Arm, Walls};
use super::{Motion, Rig, RigHold, RigKind, active};
use crate::framing::Span;
use crate::game::Game;
use crate::library::Library;
use crate::look::Camera;
#[cfg(feature = "physics")]
use crate::physics::Physics;
use crate::view::Eye;
use agentengine_core::math::real;
use agentengine_core::math::scalar::wrapf;
use agentengine_core::{Quat, Tick, Vec2, Vec3};
use agentengine_reflect::{Kind, Reflect};
use agentengine_world::{Entity, Transform, World};

/// Without the feature there is nothing to run into.
#[cfg(not(feature = "physics"))]
pub struct Physics;

#[cfg(feature = "physics")]
mod edge {
    /// Seconds for which something thin may be in the way, and for which the eye then comes past it.
    pub const PATIENCE: f32 = 0.6;
    pub const PASSES: f32 = 0.25;
    /// Seconds behind an edge that comes nearer, and how smooth the speed is that tells when.
    pub const COMES: f64 = 0.07;
    pub const STEADY: f64 = 0.04;
}
#[cfg(feature = "physics")]
use edge::{COMES, PASSES, PATIENCE, STEADY};
/// Seconds behind the player for a wish to fly, a zoom and what goes farther away for others.
const FLY: f64 = 0.15;
const ZOOM: f64 = 0.15;
const WIDEN: f64 = 0.4;
/// How much room a target gets that is kept in the picture, in metres, and the shape of the picture it counts with.
const ROOM: f64 = 1.2;
const ASPECT: f64 = 16. / 9.;
/// Of an opponent: he counts from so many metres on, and fully when he is so near.
const NEAR: [f64; 2] = [6.5, 4.];
/// It looks down on him by so many degrees, and is so many metres farther to the side.
const DOWN: f64 = 31.;
const BESIDE: f64 = 0.55;
/// So many metres he should be beside the line of sight past the target, and so many degrees from it at most.
const APART: f64 = 0.7;
const WIDE: f64 = 50.;
/// Seconds behind when it goes higher and when it turns to him, and degrees a second at most.
const LIFTS: f64 = 0.3;
const SWINGS: f64 = 0.38;
const SWING: f64 = 60.;
/// So many degrees beside the view an opponent still stands well.
const AMID: f64 = 20.;
/// The same when it is locked on him.
const LOCKED: [f64; 2] = [0.2, 240.];
/// How high the middle of an opponent is, in metres.
const CHEST: f64 = 1.;
/// So many degrees it rather turns farther than have an arm that is only half as long.
const RATHER: f64 = 40.;
/// Under a low roof it looks flatter by so many degrees at most, and down by so many at least.
const FLATTER: f64 = 14.;
const FLAT: f64 = 3.;
/// Before a wall it looks down until it has this part of its arm.
const ROOMY: f64 = 0.45;
/// Seconds until it is less far to the side beside a wall.
const NARROWS: f64 = 0.18;
/// It never looks down steeper than this by itself.
const STEEP: f64 = 74.;

/// Give the physics of a game to `work`, wherever in the state it is: a field of it, or of one of its parts.
pub fn with_physics<R>(game: &dyn Reflect, work: impl FnOnce(Option<&Physics>) -> R) -> R {
    #[cfg(feature = "physics")]
    {
        let (mut work, mut done) = (Some(work), None);
        let mut look = |item: &dyn Reflect| {
            if work.is_some()
                && let Some(physics) = item.as_any().and_then(|any| any.downcast_ref::<Physics>())
                && let Some(work) = work.take()
            {
                done = Some(work(Some(physics)));
            }
            done.is_some()
        };
        let mut found = false;
        game.each_part(&mut |part| found = found || look(part.item));
        if !found {
            // Whoever says what it is, such as a world, has no physics within.
            let within = |item: &dyn Reflect| item.part_kind() == Kind::Object && item.as_any().is_none();
            game.each_part(&mut |part| {
                if !found && within(part.item) {
                    part.item.each_part(&mut |part| found = found || look(part.item));
                }
            });
        }
        done.or_else(|| Some(work.take()?(None))).expect("it is called once")
    }
    #[cfg(not(feature = "physics"))]
    {
        let _ = (game, Kind::Leaf);
        work(None)
    }
}

/// Move the camera that is seen. After everything else in a tick, also in one in which the game stands still.
/// `cuts` were put somewhere else.
pub fn follow<G: Game>(game: &mut G, library: &Library, cuts: &[Entity]) {
    let Some(world) = game.world() else { return };
    if world.first::<Rig>().is_none() {
        return;
    }
    let front = active(world).map(|(entity, _)| entity);
    let old: Vec<Entity> =
        world.all::<Rig>().filter(|(entity, rig)| rig.now.active && Some(*entity) != front).map(|(e, _)| e).collect();
    let next =
        front.map(|entity| with_physics(game, |physics| (entity, advance(world, physics, library, entity, cuts))));
    let Some(world) = game.world_mut() else { return };
    for entity in old {
        world.get_mut::<Rig>(entity).into_iter().for_each(|rig| rig.now.active = false);
    }
    let Some((entity, (rig, place))) = next else { return };
    if let Some(place) = place
        && world.get::<Transform>(entity) != Some(&place)
    {
        world.insert(entity, place);
    }
    if world.get::<Rig>(entity) != Some(&rig) {
        world.insert(entity, rig);
    }
}

/// How the rig of this camera is after a tick, and where that puts the entity.
pub fn advance(
    world: &World,
    physics: Option<&Physics>,
    library: &Library,
    camera: Entity,
    cuts: &[Entity],
) -> (Rig, Option<Transform>) {
    #[cfg(not(feature = "physics"))]
    let _ = physics;
    let mut rig = world.get::<Rig>(camera).cloned().unwrap_or_default();
    let lens = world.get::<Camera>(camera).copied().unwrap_or_default();
    let target = rig.whom(world, camera);
    let cut = cuts.contains(&camera) || target.is_some_and(|target| cuts.contains(&target));
    // Whoever is followed can be gone. Then the camera waits where it is.
    let lost = rig.now.active && rig.target.is_some() && target.is_none();
    let other_kind = rig.now.kind != rig.kind;
    let begins = !rig.now.active || other_kind || rig.now.target != target && !lost;
    // What was seen in the tick before: this one as it was, or another.
    let before =
        if rig.now.active { Some(&rig.now) } else { world.all::<Rig>().map(|(_, r)| &r.now).find(|r| r.active) };
    let before = before.filter(|_| begins && !cut).cloned();
    let is_turned = |kind: RigKind| matches!(kind, RigKind::Behind | RigKind::Eyes | RigKind::Free);
    if let Some(before) = &before {
        if is_turned(before.kind) && is_turned(rig.kind) {
            // The player goes on to look at the same thing.
            (rig.yaw, rig.pitch) = (Some(before.aim[0]), Some(before.aim[1]));
        } else if rig.now.active && other_kind && [rig.yaw, rig.pitch] == before.aim.map(Some) {
            // Another kind begins with its own, unless somebody has just set another one.
            (rig.yaw, rig.pitch) = (None, None);
        }
    }
    let aim = rig.aim(world, camera);
    if begins {
        let Motion { seen, was, reach, zoom, shaken, fly, .. } = rig.now;
        let zoom = if rig.now.active { zoom } else { rig.zoom };
        rig.now = Motion { seen, was, reach, zoom, shaken, fly, ..Motion::default() };
    }
    let given = [rig.distance, rig.height, rig.side];
    let stands_off = matches!(rig.kind, RigKind::Behind | RigKind::Top | RigKind::Side | RigKind::Orbit);
    let known = rig.now.span.take();
    let frame = rig.frame.filter(|_| stands_off && lens.ortho.is_none());
    let span = frame.and_then(|frame| match target {
        Some(target) => Some((frame, Span::new(known, frame.size, ASPECT, world, target, library)?)),
        None => Some((frame, known?)),
    });
    if let Some((frame, mut span)) = span {
        let [distance, height, side] = span.arm(frame.thirds, &lens, ASPECT);
        if begins || cut || known.is_none() {
            (span.height, span.height_speed) = (height, 0.);
        } else {
            spring(&mut span.height, &mut span.height_speed, height.into(), WIDEN, Tick::DT);
        }
        let found = [distance, span.height, side];
        [rig.distance, rig.height, rig.side] = std::array::from_fn(|i| given[i].or(Some(found[i])));
        rig.now.span = Some(span);
    }
    let mut tick = Tock {
        world,
        #[cfg(feature = "physics")]
        physics,
        target,
        lens,
        begins: begins || cut,
        seconds: Tick::DT,
        rig,
    };
    let raw = tick.pose(aim, camera);
    let mut rig = tick.rig;
    if let (Some(span), Some(distance)) = (&mut rig.now.span, rig.distance) {
        let goal = distance * rig.now.reach;
        span.far = if begins || cut { goal } else { goal.min(span.far.max(rig.now.arm)) };
    }
    [rig.distance, rig.height, rig.side] = given;

    let mut last = if begins || cut { None } else { Some(rig.now.seen) };
    if cut {
        rig.now.blend = None;
    } else if let Some(before) = before.filter(|before| rig.change > 0. && before.flat == lens.ortho.is_some()) {
        last = Some(before.seen);
        rig.now.blend = Some(blend(&before, raw, rig.now.speed, &rig));
    }
    let mut seen = raw;
    if let Some(blend) = &mut rig.now.blend {
        blend.past += Tick::DT as f32;
        seen = blend.on(raw);
        #[cfg(feature = "physics")]
        if let Some(walls) = walls(&rig, physics, target) {
            [seen.side, seen.arm] = walls.settle(seen.pivot, seen.rotation(), [seen.side, seen.arm], rig.now.past);
        }
        if rig.now.blend.as_ref().is_some_and(|blend| blend.past >= blend.all) {
            rig.now.blend = None;
        }
    }
    (seen.shift, seen.tilt) = shake(&mut rig);
    let now = &mut rig.now;
    (now.was, now.seen) = (last.unwrap_or(seen), seen);
    (now.active, now.kind, now.flat) = (true, rig.kind, lens.ortho.is_some());
    now.aim = [rig.yaw.unwrap_or(aim[0]), rig.pitch.unwrap_or(aim[1])];
    if !lost {
        now.target = target;
    }

    let stands = match rig.kind {
        // It counts from its own place, so nobody else may move it.
        RigKind::Still if target.is_none() => return (rig, None),
        RigKind::Still => raw,
        _ => seen,
    };
    let old = world.get::<Transform>(camera).copied().unwrap_or_default();
    let place = stands.place();
    let (position, rotation) = match world.parent(camera).map(|parent| world.global(parent).affine_inverse() * place) {
        Some(place) => (place.origin, place.basis.orthonormalized().get_rotation_quaternion()),
        None => (place.origin, stands.rotation()),
    };
    (rig, Some(Transform { position, rotation, ..old }))
}

/// From where a camera would look that is not seen now, as after a cut to it. Its rig rests, so its entity is still where
/// the scene has put it, or where it was seen last. `None` if there is no such rig.
pub fn resting(game: &dyn Reflect, world: &World, library: &Library, camera: Entity) -> Option<Eye> {
    world.get::<Rig>(camera).filter(|rig| !rig.now.active)?;
    let lens = world.get::<Camera>(camera)?;
    let (rig, place) = with_physics(game, |physics| advance(world, physics, library, camera, &[camera]));
    place.map(|_| rig.now.seen.eye(lens))
}

fn goes_through(kind: RigKind) -> bool {
    !matches!(kind, RigKind::Behind | RigKind::Eyes | RigKind::Orbit)
}

/// What stops this rig, if anything does.
#[cfg(feature = "physics")]
pub fn walls<'a>(rig: &Rig, physics: Option<&'a Physics>, target: Option<Entity>) -> Option<Walls<'a>> {
    let stops = rig.solid && matches!(rig.kind, RigKind::Behind | RigKind::Orbit);
    let through = rig.now.blend.as_ref().is_some_and(|blend| blend.through);
    physics.filter(|_| stops && !through).map(|physics| {
        let walls = Walls::new(physics, &rig.layers, rig.radius, target);
        Walls { foresees: rig.foresees, ..walls }
    })
}

/// Begin a way from what the picture shows to where this rig is. `speed` is that of what it follows.
fn blend(before: &Motion, to: Pose, speed: Vec3, rig: &Rig) -> Blend {
    let still = |pose: Pose| Pose { shift: Vec3::ZERO, tilt: Vec3::ZERO, ..pose };
    let (seen, was) = (still(before.seen), still(before.was));
    let turned = |a: Pose, b: Pose| wrapf(f64::from(a.yaw) - f64::from(b.yaw), -180., 180.);
    let rest = Pose { yaw: turned(seen, to) as f32, ..seen.with(to, |a, b| a - b) };
    let mut moved = Pose { yaw: (turned(seen, was) / Tick::DT) as f32, ..seen.with(was, |a, b| (a - b) / Tick::DT) };
    moved.pivot -= speed;
    let through = goes_through(before.kind) || goes_through(rig.kind);
    Blend { rest, speed: moved, past: 0., all: rig.change, through }
}

/// Everything that a tick of a rig looks at.
struct Tock<'a> {
    world: &'a World,
    #[cfg(feature = "physics")]
    physics: Option<&'a Physics>,
    target: Option<Entity>,
    lens: Camera,
    begins: bool,
    seconds: f64,
    rig: Rig,
}

impl Tock<'_> {
    fn character(&self) -> Option<bool> {
        #[cfg(feature = "physics")]
        return self.world.get::<crate::physics::Character>(self.target?).map(|character| character.on_ground);
        #[cfg(not(feature = "physics"))]
        None
    }

    /// Where the rig wants to stand, and with walls where it can.
    fn pose(&mut self, mut aim: [f32; 2], camera: Entity) -> Pose {
        let (kind, begins, seconds) = (self.rig.kind, self.begins, self.seconds);
        let own = self.world.global(camera).origin;
        // Without a target the last place counts, and at first its own.
        let nobody = if begins { own } else { self.rig.now.feet };
        let feet = self.target.map_or(nobody, |target| self.world.global(target).origin);
        let height = f64::from(self.rig.height.unwrap_or(match kind {
            RigKind::Behind | RigKind::Eyes => 1.6,
            _ => 1.,
        }));
        let way = if begins { Vec3::ZERO } else { feet - self.rig.now.feet };
        self.rig.now.feet = feet;

        self.zoom();
        match kind {
            RigKind::Free => return self.fly(aim, own),
            RigKind::Still => return self.still(aim, own, feet + Vec3::UP * height),
            _ => {}
        }
        if kind == RigKind::Behind && self.rig.align.is_some() {
            aim = self.align(aim, way);
        }
        let mut foe = None;
        if kind == RigKind::Behind {
            foe = self.foe(feet);
            aim = self.swing(aim, foe);
        }
        if kind == RigKind::Orbit && self.rig.spin != 0. && !begins {
            aim[0] += self.rig.spin * seconds as f32;
        }
        self.rig.yaw = Some(wrapf(aim[0].into(), -180., 180.) as f32);
        self.rig.pitch = Some(aim[1]);

        let [yaw, pitch] = aim.map(f64::from);
        let (level, turned) = (rotation(yaw, 0.), rotation(yaw, pitch));
        let others = self.others();
        let middle = middle(feet, &others);
        let usual = match kind {
            RigKind::Eyes => [0., 0.12],
            RigKind::Behind | RigKind::Orbit => [0.1, 0.2],
            _ => [0.25, 0.25],
        };
        let lag = [self.rig.damping, self.rig.rise].map(|lag| lag.map(f64::from));
        let lag = [lag[0].unwrap_or(usual[0]), lag[1].unwrap_or(usual[1])];
        let goal = self.goal(middle, level, lag[0]);
        let on_ground = self.character();
        let now = &mut self.rig.now;
        if begins {
            (now.place, now.speed) = (goal, Vec3::ZERO);
        } else {
            if kind == RigKind::Eyes && on_ground == Some(false) {
                // Eyes go up and down with a jump at once. Only the steps of a stair are soft.
                now.place.y += way.y;
            }
            spring3(&mut now.place, &mut now.speed, goal, lag, seconds);
        }
        let pivot = now.place + Vec3::UP * height;

        let distance = self.rig.distance.unwrap_or(match kind {
            RigKind::Behind => 3.6,
            RigKind::Top => 12.,
            RigKind::Side => 11.,
            RigKind::Eyes => 0.,
            _ => 6.,
        });
        let mut side = self.rig.side.unwrap_or(if kind == RigKind::Behind { 0.5 } else { 0. });
        if kind == RigKind::Behind && self.rig.ahead > 0. {
            side += self.rig.now.lead.dot(level * Vec3::RIGHT) as f32;
        }
        if let Some((_, counts)) = foe {
            side += (BESIDE * counts) as f32 * if side < 0. { -1. } else { 1. };
        }
        let mut arm = f64::from(if kind == RigKind::Eyes { 0. } else { distance * self.rig.now.reach });
        let mut lens = self.lens();
        if !others.is_empty() {
            let points = others.iter().chain([&feet]).map(|at| turned.inverse() * (*at - middle));
            (arm, lens) = widen(points, arm, lens, self.lens.ortho.is_some());
        }
        let mut pose = Pose { pivot, yaw: aim[0], pitch: aim[1], arm: arm as f32, side, lens, ..Pose::default() };
        pose.yaw = self.rig.yaw.unwrap_or(pose.yaw);
        let lift = self.rig.now.lift;
        if kind == RigKind::Behind {
            pose.pitch -= self.lift(pose, foe);
        }
        self.arm(&mut pose, feet + Vec3::UP * (height * 0.5), lift);
        if kind == RigKind::Eyes {
            self.walk(way, on_ground);
        }
        pose
    }

    /// The opponent that the target must not hide: the way to him along the ground, and how much he counts, up to 1.
    fn foe(&self, feet: Vec3) -> Option<(Vec3, f64)> {
        let foe = self.rig.foe.filter(|foe| self.world.contains(*foe) && Some(*foe) != self.target)?;
        let way = self.world.global(foe).origin - feet;
        let level = Vec3::new(way.x, 0., way.z);
        let counts = smooth((NEAR[0] - level.length()) / (NEAR[0] - NEAR[1])) * smooth((3. - way.y().abs()) / 0.5);
        let counts = if self.rig.hold == RigHold::Middle { 0. } else { counts * self.is_calm() };
        (level.length() > 0.05 && (counts > 0. || self.rig.hold != RigHold::Near)).then_some((level, counts))
    }
    /// 1, and 0 for whoever aims: what is in the middle of the picture has to stay there.
    fn is_calm(&self) -> f64 {
        smooth((1.3 - f64::from(self.rig.zoom)) / 0.25)
    }

    /// Turn a little, so that the opponent stands beside the target and not behind it, nor outside of the picture. Or
    /// all the way to him, if it is locked.
    fn swing(&mut self, [yaw, mut pitch]: [f32; 2], foe: Option<(Vec3, f64)>) -> [f32; 2] {
        if self.rig.foe.is_none() && self.rig.now.swing_speed == 0. {
            return [yaw, pitch];
        }
        let mut away = 0.;
        if self.rig.align.is_none() {
            self.rig.now.alone += self.seconds as f32;
        }
        let is_locked = foe.is_some() && self.rig.hold != RigHold::Near && !self.begins;
        let off = |to: Vec3| wrapf(real::atan2(-to.x(), -to.z()).to_degrees() - f64::from(yaw), -180., 180.);
        if let Some(to) = self.middle_of_foe().filter(|_| is_locked && self.rig.hold == RigHold::Middle) {
            // When he is very near, the eye moves as much as it turns.
            let level = Vec3::new(to.x, 0., to.z).length();
            let near = smooth(level / 4.);
            away = off(to) * near;
            let up = real::atan2(to.y(), level).to_degrees() as f32;
            let [low, high] = self.rig.pitch_limits;
            pitch += (up.clamp(low, high.max(low)) - pitch) * 0.1 * near as f32;
        } else if let Some((way, counts)) = foe {
            // To the left of the view, in degrees.
            let off = off(way);
            let apart = real::asin((APART / way.length()).min(0.62)).to_degrees();
            let beside = self.beside();
            let past = off - beside;
            if is_locked || past.abs() < apart {
                away = self.around([yaw, pitch], past, apart, beside);
            } else if off.abs() > WIDE {
                away = off - WIDE * off.signum();
            }
            // The hand of the player comes first.
            if !is_locked {
                away *= counts * smooth((f64::from(self.rig.now.alone) - 0.15) / 0.5);
            }
        }
        let (mut turned, now) = (0., &mut self.rig.now);
        if self.begins {
            now.swing_speed = 0.;
        }
        let [lag, most] = if is_locked { LOCKED } else { [SWINGS, SWING] };
        spring(&mut turned, &mut now.swing_speed, away.clamp(-most * lag, most * lag), lag, self.seconds);
        [yaw + turned, pitch]
    }
    /// From the eye to the middle of the opponent. From the target he would never be quite in the middle.
    fn middle_of_foe(&self) -> Option<Vec3> {
        let foe = self.rig.foe.filter(|foe| self.world.contains(*foe))?;
        let eye = Pose { shift: Vec3::ZERO, tilt: Vec3::ZERO, ..self.rig.now.seen }.place().origin;
        Some(self.world.global(foe).origin + Vec3::UP * CHEST - eye)
    }
    /// So many degrees to the left of the view the target itself is, as the eye sees it.
    fn beside(&self) -> f64 {
        let now = &self.rig.now;
        if self.begins { 0. } else { real::atan2(now.side.into(), f64::from(now.arm).max(0.3)).to_degrees() }
    }
    /// By how many degrees it turns so that somebody stands `apart` from the target. He is `past` it now. It goes to the
    /// side where less is in the way, and else to the one that is nearer, or shows more of what is there.
    fn around(&self, aim: [f32; 2], past: f64, apart: f64, beside: f64) -> f64 {
        let cost = |sign: f64| {
            let turned = past - sign * apart;
            let outside = (beside + sign * apart).abs() - AMID;
            turned.abs() + outside.max(0.) * 1.5 + self.narrow(aim, turned) * RATHER * 2.
        };
        let room = if self.rig.now.side < 0. { 1. } else { -1. };
        let sign = if cost(room) <= cost(-room) { room } else { -room };
        past - sign * apart
    }
    /// Which part of the arm a wall takes when it turns by so many degrees to the left.
    #[cfg(feature = "physics")]
    fn narrow(&self, [yaw, pitch]: [f32; 2], turned: f64) -> f64 {
        let Some(walls) = walls(&self.rig, self.physics, self.target).filter(|_| !self.begins) else { return 0. };
        let now = &self.rig.now;
        let long = f64::from(self.rig.distance.unwrap_or(3.6) * now.reach);
        let turned = rotation(f64::from(yaw) + turned, f64::from(pitch - now.lift).min(-5.));
        let side = walls.beside(now.pivot, turned, now.side);
        1. - (walls.behind(now.pivot, turned, side, long) / long.max(0.1)).min(1.)
    }
    #[cfg(not(feature = "physics"))]
    fn narrow(&self, _: [f32; 2], _: f64) -> f64 {
        0.
    }

    /// By how many degrees it looks from higher up than the player wants.
    fn lift(&mut self, pose: Pose, foe: Option<(Vec3, f64)>) -> f32 {
        let pitch = f64::from(pose.pitch);
        // Whoever looks up wants to see what is there.
        let may = self.is_calm() * smooth((12. - pitch) / 20.);
        let for_foe = foe.map_or(0., |(_, counts)| (pitch + DOWN).max(0.) * counts);
        let goal = self.over(pose, for_foe) * may;
        let (begins, now) = (self.begins, &mut self.rig.now);
        if begins {
            (now.lift, now.lift_speed) = (goal as f32, 0.);
        } else if goal != 0. || now.lift != 0. {
            spring(&mut now.lift, &mut now.lift_speed, goal, LIFTS, self.seconds);
            if goal == 0. && now.lift.abs() < 1e-3 {
                (now.lift, now.lift_speed) = (0., 0.);
            }
        }
        now.lift
    }
    /// At least `least`, and more for a wall, the nearer it brings the eye. Less where there is no room up there.
    #[cfg(feature = "physics")]
    fn over(&self, pose: Pose, least: f64) -> f64 {
        let most = f64::from(self.rig.over).min(STEEP + f64::from(pose.pitch)).max(0.);
        let long = f64::from(pose.arm);
        let is_asked = most.max(least) > 0. && long > 0.1;
        let Some(walls) = walls(&self.rig, self.physics, self.target).filter(|_| is_asked) else { return least };
        // The ground is no wall.
        let turned = |down: f64| rotation(pose.yaw.into(), f64::from(pose.pitch).min(-FLAT) - down);
        // Beside a wall it first gets less far to the side.
        let wide = f64::from(pose.side);
        let side = if most > 0. { narrower(&walls, pose.pivot, turned(0.), wide, long) } else { wide } as f32;
        let reach = |down: f64| {
            let turned = turned(down);
            walls.behind(pose.pivot, turned, walls.beside(pose.pivot, turned, side), long)
        };
        let near = reach(0.);
        // Beside something thin it stays where it is.
        let short = if self.rig.now.past { 0. } else { smooth((0.8 - near / long) / 0.45) };
        // As steep as it takes to have some room, and with its back to a wall that is steep. Below a roof the steepest
        // has less of it than one between.
        let need = long * ROOMY;
        let steep = if short > 0. && near < need {
            let tries = [0.2, 0.4, 0.6, 0.8, 1.].map(|share| (share * most, reach(share * most)));
            let best = tries.into_iter().fold((0., near), |best, one| if one.1 > best.1 + 0.02 { one } else { best });
            least_that(best.0, |down| reach(down) >= need.min(best.1 * 0.96))
        } else {
            0.
        };
        let goal = least.max(most * short * 0.6).max(steep * short);
        // A low roof would only bring it nearer.
        let down = if goal > 0. { reach(goal) } else { 0. };
        let mut up = if goal > 0. { smooth((down / near.max(0.2) - 0.45) / 0.4) } else { 0. };
        // Below one it is farther away when it looks flatter.
        let flatter = (-FLAT - f64::from(pose.pitch)).clamp(0., FLATTER) * smooth((0.95 - near / long) / 0.2);
        if most <= 0. || flatter == 0. {
            return goal * up;
        }
        let far = reach(-flatter);
        up *= 1. - smooth((far / down.max(0.2) - 1.3) / 0.5);
        let gains = smooth((far / near.max(0.2) - 1.1) / 0.3) * (1. - up);
        // No flatter than it has to: from higher up one sees more.
        let flat = if gains > 0. { least_that(flatter, |up| reach(-up) > far * 0.97) } else { 0. };
        goal * up - flat * gains
    }
    #[cfg(not(feature = "physics"))]
    fn over(&self, _: Pose, least: f64) -> f64 {
        let _ = STEEP;
        least
    }

    /// How long the arm is: softly, and with walls at once shorter in front of one.
    fn arm(&mut self, pose: &mut Pose, _middle: Vec3, _lift: f32) {
        let (goal, seconds) = (f64::from(pose.arm), self.seconds);
        let now = &mut self.rig.now;
        if self.begins {
            (now.arm, now.arm_speed, now.side, now.side_speed) = (pose.arm, 0., pose.side, 0.);
        }
        #[cfg(feature = "physics")]
        if let Some(walls) = walls(&self.rig, self.physics, self.target) {
            return self.arm_between(&walls, pose, _middle, _lift);
        }
        let now = &mut self.rig.now;
        spring(&mut now.arm, &mut now.arm_speed, goal, WIDEN, seconds);
        spring(&mut now.side, &mut now.side_speed, pose.side.into(), WIDEN, seconds);
        (pose.arm, pose.side) = (now.arm, now.side);
    }

    #[cfg(feature = "physics")]
    fn arm_between(&mut self, walls: &Walls, pose: &mut Pose, middle: Vec3, lift: f32) {
        let (goal, out, seconds) = (f64::from(pose.arm), f64::from(self.rig.out), self.seconds);
        let now = &mut self.rig.now;
        // Where the target has gone around a corner, or under a low roof, the way to the pivot is not free either.
        let way = pose.pivot - middle;
        pose.pivot = middle + way * (walls.reach(middle, way) / way.length().max(1e-6)).min(1.);
        let turned = pose.rotation();
        let before = now.side;
        let wide = f64::from(pose.side);
        let wanted = if self.rig.over > 0. { narrower(walls, pose.pivot, turned, wide, goal) } else { wide };
        let lag = if wanted == wide { out } else { NARROWS };
        spring(&mut now.side, &mut now.side_speed, wanted, lag, seconds);
        let room = walls.beside(pose.pivot, turned, now.side);
        if room.abs() < now.side.abs() {
            (now.side, now.side_speed) = (room, 0.);
        } else if now.side.abs() > before.abs() {
            // Behind a door the arm stays narrow until it is through.
            let wider = now.side + now.side.signum() * 0.03;
            if walls.behind(pose.pivot, turned, wider, goal) + 0.05 < walls.behind(pose.pivot, turned, before, goal) {
                (now.side, now.side_speed) = (before, 0.);
            }
        }
        let hard = walls.behind(pose.pivot, turned, now.side, goal);
        let aim = [pose.yaw, pose.pitch].map(f64::from);
        if self.begins {
            (now.pivot, now.glide, now.glide_speed) = (pose.pivot, Vec3::ZERO, Vec3::ZERO);
        } else {
            let glides = (pose.pivot - now.pivot) / seconds;
            spring3(&mut now.glide, &mut now.glide_speed, glides, [STEADY; 2], seconds);
            now.pivot = pose.pivot;
            let turned = [wrapf(aim[0] - f64::from(now.aim[0]), -180., 180.), aim[1] - f64::from(now.aim[1] - lift)];
            for (axis, turned) in turned.into_iter().enumerate() {
                spring(&mut now.turns[axis], &mut now.turns_speed[axis], turned / seconds, STEADY, seconds);
            }
        }
        let arm = Arm { pivot: pose.pivot, side: now.side, aim };
        let limit = walls.comes(arm, goal, now.glide, now.turns.map(f64::from));
        let thin = hard < goal && walls.is_thin(arm, hard, goal);
        if now.past && !thin && f64::from(now.arm) > hard + 0.01 {
            // It has turned out to be a wall. Come past it now, but do not jump.
            now.blocked = now.blocked.max(PATIENCE);
        } else {
            now.past = thin;
        }
        let passes = if now.past { seconds } else { -2. * seconds };
        now.blocked = (now.blocked + passes as f32).clamp(0., PATIENCE + PASSES);
        let mut most = goal.min(limit);
        if !now.past {
            most = most.min(hard);
        } else if now.blocked > PATIENCE {
            let come = smooth(f64::from((now.blocked - PATIENCE) / PASSES));
            most = most.min(most + (hard - most) * come);
        }
        if f64::from(now.arm) > most {
            spring(&mut now.arm, &mut now.arm_speed, most, COMES, seconds);
        } else {
            spring(&mut now.arm, &mut now.arm_speed, most, out, seconds);
            now.arm = now.arm.min(most as f32);
        }
        if !now.past && f64::from(now.arm) > hard {
            (now.arm, now.arm_speed) = (hard as f32, 0.);
        }
        let [_, arm] = walls.settle(pose.pivot, turned, [now.side, now.arm], now.past);
        if arm < now.arm {
            (now.arm, now.arm_speed) = (arm, 0.);
            if walls.foresees && now.past {
                // It cannot look past it from there, and would go out again and be thrown back in every tick.
                now.blocked = PATIENCE + PASSES;
            }
        }
        (pose.side, pose.arm) = (now.side, now.arm);
    }

    fn zoom(&mut self) {
        let (goal, seconds) = (f64::from(self.rig.zoom.max(0.05)), self.seconds);
        let now = &mut self.rig.now;
        spring(&mut now.zoom, &mut now.zoom_speed, goal, ZOOM, seconds);
        spring(&mut now.punch, &mut now.punch_speed, 0., super::PUNCH, seconds);
    }
    /// Degrees or metres from top to bottom, with the zoom.
    fn lens(&self) -> f32 {
        let larger = f64::from(self.rig.now.zoom * (1. + self.rig.now.punch)).max(0.05);
        match self.lens.ortho {
            Some(height) => (f64::from(height) / larger) as f32,
            None if larger == 1. => self.lens.fov,
            None => {
                let half = real::tan(f64::from(self.lens.fov).to_radians() * 0.5) / larger;
                (real::atan(half) * 2.).to_degrees() as f32
            }
        }
    }

    /// Where the others are that have to be in the picture.
    fn others(&self) -> Vec<Vec3> {
        if !matches!(self.rig.kind, RigKind::Top | RigKind::Side | RigKind::Orbit) {
            return Vec::new();
        }
        let there = self.rig.also.iter().filter(|entity| self.world.contains(**entity));
        there.map(|entity| self.world.global(*entity).origin).collect()
    }

    /// What it follows: the target, or a place ahead of it, when that has left the dead zone.
    fn goal(&mut self, at: Vec3, level: Quat, lag: f64) -> Vec3 {
        let (kind, begins, seconds) = (self.rig.kind, self.begins, self.seconds);
        let offset = if matches!(kind, RigKind::Behind | RigKind::Eyes) { Vec3::ZERO } else { self.rig.offset };
        let now = &mut self.rig.now;
        let mut goal = at + offset;
        if matches!(kind, RigKind::Top | RigKind::Side) {
            let before = now.zone;
            if begins {
                now.zone = at;
            } else {
                let up = if kind == RigKind::Side { Vec3::UP } else { level * Vec3::FORWARD };
                let mut away = at - now.zone;
                for (axis, whole) in [(level * Vec3::RIGHT, self.rig.dead_zone.x), (up, self.rig.dead_zone.y)] {
                    let half = f64::from(whole) * 0.5;
                    away -= axis * away.dot(axis).clamp(-half, half);
                }
                now.zone += away;
            }
            // Whoever runs evenly is that far behind, although the camera itself is late.
            let ahead = f64::from(self.rig.ahead);
            let ahead = if ahead > 0. { ahead + lag } else { 0. };
            let ahead = if begins { Vec3::ZERO } else { (now.zone - before) * (ahead / seconds) };
            if begins {
                (now.lead, now.lead_speed) = (Vec3::ZERO, Vec3::ZERO);
            }
            // Slower than the rest, for it turns around with every step to the other side.
            spring3(&mut now.lead, &mut now.lead_speed, Vec3::new(ahead.x, 0., ahead.z), [0.5, 0.5], seconds);
            goal = now.zone + now.lead + offset;
        }
        if kind == RigKind::Behind && self.rig.ahead > 0. {
            // Only across the picture: ahead of somebody who runs away from it, it would come nearer. It counts for
            // `side`, so that a wall there only takes that away.
            let right = level * Vec3::RIGHT;
            let across = if begins { 0. } else { (at - now.zone).dot(right) / seconds };
            now.lead = right * (across.clamp(-20., 20.) * (f64::from(self.rig.ahead) + lag));
            now.zone = at;
        }
        match self.rig.limits {
            Some(limits) => goal.max(limits.from.min(limits.to)).min(limits.to.max(limits.from)),
            None => goal,
        }
    }

    /// Turn to where the target goes, unless the player has just looked around.
    fn align(&mut self, [yaw, pitch]: [f32; 2], way: Vec3) -> [f32; 2] {
        let lag = f64::from(self.rig.align.unwrap_or(1.)).max(0.05);
        let now = &mut self.rig.now;
        now.alone += self.seconds as f32;
        let speed = real::sqrt(way.x() * way.x() + way.z() * way.z()) / self.seconds;
        let mut away = 0.;
        if speed > 0.5 && now.alone > 1. {
            let there = real::atan2(-way.x(), -way.z()).to_degrees();
            away = wrapf(there - f64::from(yaw), -180., 180.);
            // Whoever comes towards the camera is not turned around.
            away *= smooth((150. - away.abs()) / 60.) * smooth(speed / 3.);
        }
        let mut turned = 0.;
        spring(&mut turned, &mut now.turn_speed, away, lag, self.seconds);
        [yaw + turned, pitch]
    }

    /// The head goes up and down with every step, and to the side with every second one.
    fn walk(&mut self, way: Vec3, on_ground: Option<bool>) {
        let seconds = self.seconds;
        let now = &mut self.rig.now;
        let speed = real::sqrt(way.x() * way.x() + way.z() * way.z()) / seconds;
        let speed = if on_ground == Some(false) { 0. } else { speed.min(12.) };
        spring(&mut now.pace, &mut now.pace_speed, speed, 0.2, seconds);
        let pace = f64::from(now.pace).max(0.);
        // Two steps, which are longer when somebody runs.
        let long = 1.1 + 0.24 * pace;
        now.steps = ((f64::from(now.steps) + pace / long * seconds) % 1.) as f32;
    }

    fn fly(&mut self, aim: [f32; 2], own: Vec3) -> Pose {
        let (speed, seconds) = (f64::from(self.rig.speed), self.seconds);
        (self.rig.yaw, self.rig.pitch) = (Some(aim[0]), Some(aim[1]));
        let now = &mut self.rig.now;
        if self.begins {
            (now.place, now.speed, now.lead_speed) = (own, Vec3::ZERO, Vec3::ZERO);
        }
        let fly = std::mem::replace(&mut now.fly, Vec3::ZERO);
        let turned = rotation(aim[0].into(), aim[1].into());
        let wish = turned * Vec3::new(fly.x, 0., -fly.z) + Vec3::UP * fly.y();
        spring3(&mut now.speed, &mut now.lead_speed, wish * speed, [FLY; 2], seconds);
        now.place += now.speed * seconds;
        let (pivot, lens) = (now.place, self.lens());
        Pose { pivot, yaw: aim[0], pitch: aim[1], lens, ..Pose::default() }
    }

    fn still(&mut self, aim: [f32; 2], own: Vec3, at: Vec3) -> Pose {
        let mut pose = Pose { pivot: own, yaw: aim[0], pitch: aim[1], lens: self.lens(), ..Pose::default() };
        if self.target.is_some() {
            let lag = [self.rig.damping, self.rig.rise].map(|lag| f64::from(lag.unwrap_or(0.25)));
            let now = &mut self.rig.now;
            if self.begins {
                (now.place, now.speed) = (at, Vec3::ZERO);
            }
            spring3(&mut now.place, &mut now.speed, at, lag, self.seconds);
            if (now.place - own).length() > 0.01 {
                let place = Transform::at(own).look_at(now.place);
                [pose.yaw, pose.pitch] = angles(place.matrix().basis);
            }
        }
        pose
    }
}

/// The least number up to `most` for which it is so. `most` if there is none.
#[cfg(feature = "physics")]
fn least_that(most: f64, is_so: impl Fn(f64) -> bool) -> f64 {
    let (mut not, mut so) = (0., most);
    for _ in 0..5 {
        let half = (not + so) * 0.5;
        if is_so(half) { so = half } else { not = half }
    }
    so
}

/// How far to the side the eye stands best: along a wall it would be in it otherwise, and before the face of whom it
/// follows.
#[cfg(feature = "physics")]
fn narrower(walls: &Walls, pivot: Vec3, turned: Quat, wide: f64, long: f64) -> f64 {
    let room = f64::from(walls.beside(pivot, turned, wide as f32));
    // Half a metre more counts most when there is hardly any.
    let part = |side: f64| real::sqrt(walls.behind(pivot, turned, side as f32, long) / long.max(0.1));
    let all = part(room);
    if all >= 0.9 {
        return wide;
    }
    let mut best = (all, wide);
    for share in [0.66, 0.33, 0.] {
        let part = part(room * share) - 0.2 * (1. - share);
        if part > best.0 + 0.05 {
            best = (part, room * share);
        }
    }
    best.1
}

/// The middle of the box around all of them.
fn middle(first: Vec3, others: &[Vec3]) -> Vec3 {
    let (low, high) = others.iter().fold((first, first), |(low, high), at| (low.min(*at), high.max(*at)));
    if others.is_empty() { first } else { (low + high) * 0.5 }
}
/// So far away, or with such a lens, that all of these are in the picture. They count from the middle, as the eye is
/// turned.
fn widen(points: impl Iterator<Item = Vec3>, arm: f64, lens: f32, flat: bool) -> (f64, f32) {
    let half = if flat { 1. } else { real::tan(f64::from(lens).to_radians() * 0.5) };
    let need = |at: Vec3| {
        let high = (at.y().abs() + ROOM).max((at.x().abs() + ROOM) / ASPECT);
        if flat { high * 2. } else { at.z() + high / half }
    };
    let most = points.map(need).fold(0., f64::max);
    if flat { (arm, lens.max(most as f32)) } else { (arm.max(most), lens) }
}

/// Shaking, the kick and the steps of the head, on top of a pose.
fn shake(rig: &mut Rig) -> (Vec3, Vec3) {
    let seconds = Tick::DT;
    let (mut shift, mut tilt) = (Vec3::ZERO, Vec3::ZERO);
    if rig.trauma > 0. {
        rig.now.shaken += seconds;
        let hard = f64::from(rig.trauma * rig.trauma);
        let shaken = rig.now.shaken;
        // Two waves whose lengths do not fit together look random and yet are smooth.
        let wave =
            |a: f64, b: f64, start: f64| 0.6 * real::sin(shaken * a + start) + 0.4 * real::sin(shaken * b + start * 2.);
        let way = Vec3::new(wave(47., 71., 0.3) as f32, wave(53., 79., 1.7) as f32, wave(41., 67., 4.1) as f32);
        shift = way * (hard * f64::from(rig.shake_size));
        let turn = Vec3::new(wave(43., 73., 2.9) as f32, wave(59., 37., 5.3) as f32, wave(39., 61., 0.9) as f32);
        tilt = turn * (hard * f64::from(rig.shake_degrees));
        rig.trauma = (rig.trauma - (seconds / f64::from(rig.shake_seconds.max(0.01))) as f32).max(0.);
    }
    let now = &mut rig.now;
    if now.kick != Vec2::ZERO || now.kick_speed != Vec2::ZERO {
        spring(&mut now.kick.x, &mut now.kick_speed.x, 0., super::KICK, seconds);
        spring(&mut now.kick.y, &mut now.kick_speed.y, 0., super::KICK, seconds);
        if now.kick.length() < 1e-4 && now.kick_speed.length() < 1e-3 {
            (now.kick, now.kick_speed) = (Vec2::ZERO, Vec2::ZERO);
        }
        tilt += Vec3::new(now.kick.x, now.kick.y, 0.);
    }
    if rig.kind == RigKind::Eyes && rig.bob > 0. {
        let turn = std::f64::consts::TAU * f64::from(now.steps);
        let far = f64::from(rig.bob) * smooth(f64::from(now.pace) / 5.);
        shift += Vec3::new((real::sin(turn) * far * 0.6) as f32, (-real::cos(turn * 2.) * far) as f32, 0.);
    }
    tilt.z -= rig.lean;
    (shift, tilt)
}
