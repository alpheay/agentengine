//! Forces and blows. They wait in the state for the next step, so that they reach what the same
//! step of the game has just made.
use super::Character;
use super::dim::*;
use super::physics::Physics;
use agentengine_world::{Entity, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub(super) enum Push {
    Force { on: u64, force: Vector, at: Option<Vector> },
    Impulse { on: u64, impulse: Vector, at: Option<Vector> },
    Torque { on: u64, torque: AngVector },
    Explosion { at: Vector, radius: f32, impulse: f32 },
}

impl Physics {
    /// Push a body for one step, in newtons. Call it in every step for as long as it lasts.
    pub fn push(&mut self, entity: Entity, force: Point) {
        self.state.pushes.push(Push::Force { on: entity.to_bits(), force: inward(force), at: None });
    }
    /// The same at a place in the world, so that it also turns.
    pub fn push_at(&mut self, entity: Entity, force: Point, place: Point) {
        let (force, at) = (inward(force), Some(inward(place)));
        self.state.pushes.push(Push::Force { on: entity.to_bits(), force, at });
    }
    /// Hit a body once: kilograms times metres per second. With a mass of 1 it changes the
    /// velocity by this. A character feels it too.
    pub fn hit(&mut self, entity: Entity, impulse: Point) {
        self.state.pushes.push(Push::Impulse { on: entity.to_bits(), impulse: inward(impulse), at: None });
    }
    /// The same at a place in the world, so that it also turns.
    pub fn hit_at(&mut self, entity: Entity, impulse: Point, place: Point) {
        let (impulse, at) = (inward(impulse), Some(inward(place)));
        self.state.pushes.push(Push::Impulse { on: entity.to_bits(), impulse, at });
    }
    /// Turn a body for one step, in newton metres.
    pub fn turn(&mut self, entity: Entity, torque: Spin) {
        let torque = torque_inward(torque);
        self.state.pushes.push(Push::Torque { on: entity.to_bits(), torque });
    }
    /// Hit everything within the radius away from a place. The impulse is that at the middle and
    /// gets less towards the edge. Walls do not hold it back.
    pub fn explode(&mut self, place: Point, radius: f32, impulse: f32) {
        self.state.pushes.push(Push::Explosion { at: inward(place), radius, impulse });
    }

    pub(super) fn apply_pushes(&mut self, world: &mut World) {
        self.state.problems.clear();
        for push in std::mem::take(&mut self.state.pushes) {
            let (on, amount, at) = match &push {
                Push::Explosion { at, radius, impulse } => {
                    self.blast(world, *at, *radius, *impulse);
                    continue;
                }
                Push::Force { on, force, at } => (*on, *force, *at),
                Push::Impulse { on, impulse, at } => (*on, *impulse, *at),
                Push::Torque { on, torque } => {
                    let finite = spin_is_finite(spin_outward(*torque));
                    (*on, if finite { Vector::ZERO } else { Vector::splat(f32::NAN) }, None)
                }
            };
            let entity = Entity::from_bits(on);
            let entity = self.carrier(world, entity).unwrap_or(entity);
            let link = self.link(entity);
            let name = link.map_or_else(|| world.label(entity), |link| link.name.clone());
            let refuse = |cause: &str, fix: &str| crate::common::Problem {
                entity: name.clone(),
                cause: cause.into(),
                fix: fix.into(),
            };
            if !amount.is_finite() || at.is_some_and(|at| !at.is_finite()) {
                self.state.problems.push(refuse("it was pushed with something that is not a number", "check the push"));
                continue;
            }
            if let (Push::Impulse { .. }, Some(character)) = (&push, world.get_mut::<Character>(entity)) {
                character.velocity += outward(amount / character.mass.max(1e-3));
                continue;
            }
            let rigid = link.and_then(|link| link.rigid);
            let rigid = rigid.and_then(|handle| self.state.bodies.get_mut(handle)).filter(|rigid| rigid.is_dynamic());
            let Some(rigid) = rigid else {
                let fix = "give it a `Body` of the kind dynamic, or change the velocity of its body or character";
                self.state.problems.push(refuse("it was pushed, but nothing can push it", fix));
                continue;
            };
            match push {
                Push::Force { force, at: None, .. } => rigid.add_force(force, true),
                Push::Force { force, at: Some(at), .. } => rigid.add_force_at_point(force, at, true),
                Push::Impulse { impulse, at: None, .. } => rigid.apply_impulse(impulse, true),
                Push::Impulse { impulse, at: Some(at), .. } => rigid.apply_impulse_at_point(impulse, at, true),
                Push::Torque { torque, .. } => rigid.add_torque(torque, true),
                Push::Explosion { .. } => {}
            }
        }
    }

    fn blast(&mut self, world: &mut World, place: Vector, radius: f32, impulse: f32) {
        if !(place.is_finite() && radius > 0. && impulse.is_finite()) {
            return;
        }
        let state = &mut *self.state;
        for link in state.links.iter().flatten() {
            let Some(rigid) = link.rigid.and_then(|handle| state.bodies.get(handle)) else { continue };
            if !rigid.is_dynamic() && !link.walks {
                continue;
            }
            // From the nearest place of its shape, so that a large thing beside it is not missed.
            let near = rigid.colliders().iter().filter_map(|handle| state.colliders.get(*handle));
            let near = near.map(|solid| solid.shape().project_point(solid.position(), place, true).point);
            let near = near.min_by(|a, b| a.distance_squared(place).total_cmp(&b.distance_squared(place)));
            let distance = near.unwrap_or(rigid.translation()).distance(place);
            if distance >= radius {
                continue;
            }
            let away = (rigid.center_of_mass() - place).try_normalize().unwrap_or(inward(UP));
            let blow = away * impulse * (1. - distance / radius);
            if link.walks {
                if let Some(character) = world.get_mut::<Character>(Entity::from_bits(link.entity)) {
                    character.velocity += outward(blow / character.mass.max(1e-3));
                }
            } else if let Some(rigid) = link.rigid.and_then(|handle| state.bodies.get_mut(handle)) {
                rigid.apply_impulse_at_point(blow, near.unwrap_or(rigid.center_of_mass()), true);
            }
        }
    }

    /// Forces last for one step.
    pub(super) fn end_pushes(&mut self) {
        for link in self.state.links.iter().flatten().filter(|link| link.body.is_some()) {
            let Some(rigid) = link.rigid.and_then(|handle| self.state.bodies.get(handle)) else { continue };
            if rigid.user_force() == Vector::ZERO && rigid.user_torque() == spin_inward(Spin::default()) {
                continue;
            }
            let rigid = link.rigid.and_then(|handle| self.state.bodies.get_mut(handle)).expect("it was just there");
            rigid.reset_forces(false);
            rigid.reset_torques(false);
        }
    }
}
