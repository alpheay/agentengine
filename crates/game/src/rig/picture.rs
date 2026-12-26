//! What a rig shows between two ticks.
#[cfg(not(feature = "physics"))]
use super::follow::Physics;
use super::follow::{advance, with_physics};
use super::pose::smooth;
use super::{Rig, RigKind, active};
use crate::game::Game;
use crate::library::Library;
use crate::look::Camera;
#[cfg(feature = "physics")]
use crate::physics::Physics;
use crate::view::{Eye, View};
use agentengine_core::{Transform3D, Vec2};
use agentengine_world::{Entity, World};

/// How much is left of whoever is nearest without being hidden.
const LEAST: f32 = 0.3;

/// The camera at the moment of a picture.
pub struct Shown {
    pub camera: Entity,
    pub eye: Eye,
    pub view: View,
    /// Where the camera is without shaking, for what hangs on it.
    pub place: Transform3D,
    /// This one is so near that only its shadow is drawn.
    pub unseen: Option<Entity>,
    /// This one is near, and so much of it is left. See [`Rig::thins`].
    pub thin: Option<(Entity, f32)>,
    /// How far around the line to whom things fade, see [`Rig::fades`].
    pub fades: Option<(Entity, f32)>,
}

/// `weight` goes from the tick before, 0, to the last one, 1. `motion` is what the mouse did and no tick has seen.
/// `share` is how much of shaking, kicks and steps the player wants to see.
pub fn shown<G: Game>(game: &G, library: &Library, weight: f64, motion: Vec2, share: f32) -> Option<Shown> {
    let world = game.world()?;
    active(world)?;
    with_physics(game, |physics| one(world, physics, library, weight, motion, share))
}

#[cfg_attr(not(feature = "physics"), allow(unused_variables))]
fn one(
    world: &World,
    physics: Option<&Physics>,
    library: &Library,
    weight: f64,
    motion: Vec2,
    share: f32,
) -> Option<Shown> {
    let (camera, rig) = active(world)?;
    let lens = world.get::<Camera>(camera)?;
    let first;
    let rig: &Rig = if rig.now.active {
        rig
    } else {
        // No tick has moved it yet.
        first = advance(world, physics, library, camera, &[camera]).0;
        &first
    };
    let mut pose = rig.now.was.between(rig.now.seen, weight);
    if motion != Vec2::ZERO && rig.sensitivity() > 0. {
        let turned = motion * f64::from(-rig.sensitivity());
        let up = if rig.invert { -turned.y } else { turned.y };
        // The limits are those of the player. A change from another camera comes on top.
        let extra = rig.pitch.map_or(0., |own| rig.now.seen.pitch - own);
        let [low, high] = rig.pitch_limits;
        let own = pose.pitch - extra;
        pose.yaw += turned.x;
        pose.pitch = extra + (own + up).clamp(low.min(own), high.max(low).max(own));
    }
    (pose.shift, pose.tilt) = (pose.shift * f64::from(share), pose.tilt * f64::from(share));
    let target = rig.whom(world, camera);
    #[cfg(feature = "physics")]
    if (weight < 1. || motion != Vec2::ZERO)
        && let Some(walls) = super::follow::walls(rig, physics, target)
    {
        [pose.side, pose.arm] = walls.settle(pose.pivot, pose.rotation(), [pose.side, pose.arm], rig.now.past);
    }
    let view = View {
        yaw: pose.yaw,
        pitch: pose.pitch,
        arm: pose.arm,
        side: pose.side,
        speed: rig.sensitivity(),
        limits: rig.pitch_limits,
    };
    // The other two do not stand behind anybody.
    let stands_behind = !matches!(rig.kind, RigKind::Free | RigKind::Still);
    let far = pose.arm.hypot(pose.side);
    // Whoever shall fill the picture is near without a wall.
    let own = rig.now.span.filter(|_| rig.distance.is_none()).map_or(f32::INFINITY, |span| span.far);
    let (hide, fade) = (rig.hide.min(own * 0.5), rig.thins.min(own * 0.95));
    let near = stands_behind && far < hide;
    let thins = stands_behind && rig.kind != RigKind::Eyes && !near && far < fade;
    let left = LEAST + (1. - LEAST) * smooth(f64::from((far - hide) / (fade - hide).max(0.01))) as f32;
    let thin = target.filter(|_| thins).map(|target| (target, left));
    // Whoever is not drawn, or looks out of the eyes of somebody, does not have to be seen.
    let fades =
        target.filter(|_| rig.fades > 0. && !near && rig.kind != RigKind::Eyes).map(|target| (target, rig.fades));
    let unseen = target.filter(|_| near);
    // A coin is looked at from nearer than most lenses allow.
    let lens = &Camera { near: lens.near.min(own * 0.3), ..*lens };
    Some(Shown { camera, eye: pose.eye(lens), view, place: pose.place(), unseen, thin, fades })
}
