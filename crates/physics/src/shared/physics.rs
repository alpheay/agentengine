//! What the physics knows, and one step of it.
use super::dim::*;
use super::events::{Event, Listener, Rules};
use super::push::Push;
use super::{Body, Joint};
use crate::common::{BodyKind, LayerTable, Layers, Model, Models, Problem};
use agentengine_core::Tick;
use agentengine_reflect::StateHash;
use agentengine_world::{Entity, World};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Moves the bodies and characters of a world, and answers what is where. Keep it in the state of
/// the game beside the [`World`] and call [`step`](Self::step) once in each step of the game.
pub struct Physics {
    /// Metres per second per second. With a unit these are units.
    pub gravity: Point,
    /// How many units of the game are a metre. It only decides what is small and what is slow.
    pub unit: f32,
    /// More make tall stacks and long chains stiffer, and cost time.
    pub iterations: u32,
    pub(super) state: Box<State>,
    pub(super) work: Workspace,
    /// The version of the colliders that the state has seen. Only saves time.
    pub(super) colliders_seen: Option<u64>,
}

/// Everything that decides how it goes on. The save holds exactly this.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct State {
    pub bodies: RigidBodySet,
    pub colliders: ColliderSet,
    pub joints: ImpulseJointSet,
    pub islands: IslandManager,
    pub broad: BroadPhaseBvh,
    pub narrow: NarrowPhase,
    /// What was made from each entity, by its index.
    pub links: Vec<Option<Box<Link>>>,
    /// The gravity of the last step. Another one wakes everything.
    pub felt: Vector,
    /// Joints and bodies that the next step removes.
    pub loose: Vec<ImpulseJointHandle>,
    pub gone: Vec<RigidBodyHandle>,
    /// Joints to the world need a body there.
    pub world: Option<RigidBodyHandle>,
    pub layers: LayerTable,
    pub models: Models<Point>,
    pub pushes: Vec<Push>,
    /// Pairs that touch, and whether one is a sensor.
    pub touching: BTreeMap<(u64, u64), (u64, u64, bool)>,
    pub events: Vec<Event>,
    /// Those that happened between two steps.
    pub upcoming: Vec<Event>,
    /// Pushes that went wrong in the last step.
    pub problems: Vec<Problem>,
}

/// An entity as it was last seen, and what stands for it. Whatever differs from this at the
/// next step was changed by the game.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Link {
    pub entity: u64,
    pub name: String,
    pub parent: Option<u64>,
    #[serde(with = "place")]
    pub place: Place,
    /// In the world, with all parents.
    pub pose: Pose,
    pub scale: Vector,
    pub body: Option<Body>,
    pub collider: Option<Outfit>,
    pub joint: Option<Joint>,
    pub walks: bool,
    /// The body of Rapier.
    pub rigid: Option<RigidBodyHandle>,
    pub awake: bool,
    pub fastened: Option<ImpulseJointHandle>,
    /// The length of a spring or a rope without one of its own.
    pub length: f32,
    pub drive: Option<super::joints::Drive>,
    pub walker: super::walk::Walker,
    pub problems: Vec<Problem>,
}

/// A collider as it was last seen.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Outfit {
    /// Hashes: a few points and all else, all points, and all but the shape.
    pub glance: u64,
    pub shape: u64,
    pub look: u64,
    pub scale: Vector,
    /// The entity whose body carries it.
    pub carrier: Option<u64>,
    pub handle: Option<ColliderHandle>,
}

mod place {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(place: &Place, to: S) -> Result<S::Ok, S::Error> {
        parts(place).serialize(to)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Place, D::Error> {
        Ok(whole(Deserialize::deserialize(from)?))
    }
}

/// Memory that Rapier uses again. It never decides anything.
#[derive(Default)]
pub(super) struct Workspace {
    pipeline: PhysicsPipeline,
    ccd: CCDSolver,
    pub multibodies: MultibodyJointSet,
    pub soft: SoftBodySet,
}

impl Clone for Physics {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            ..Self { gravity: self.gravity, unit: self.unit, iterations: self.iterations, ..Self::new() }
        }
    }
}

impl Default for Physics {
    fn default() -> Self {
        Self::new()
    }
}

impl Physics {
    /// For a game that measures in metres.
    pub fn new() -> Self {
        Self::with_unit(1.)
    }
    /// For a game with so many units in a metre, such as 100 pixels. Gravity is then 981.
    pub fn with_unit(unit: f32) -> Self {
        Self {
            gravity: UP * (-9.81 * f64::from(unit)),
            unit,
            iterations: 4,
            state: Box::default(),
            work: Workspace::default(),
            colliders_seen: None,
        }
    }

    /// The step of the simulation: 1/60 of a second.
    pub(super) const SECONDS: f32 = Tick::DT as f32;

    pub(super) fn parameters(&self) -> IntegrationParameters {
        IntegrationParameters {
            dt: Self::SECONDS,
            length_unit: if self.unit.is_finite() { self.unit.max(1e-3) } else { 1. },
            num_solver_iterations: self.iterations.clamp(1, 100) as usize,
            // Without it a motor or a chain gives way under a weight that it could hold.
            warmstart_joints: true,
            ..Default::default()
        }
    }

    /// Simulate one step of 1/60 second: take over what has changed in the world, move everything,
    /// and write the places and velocities back.
    pub fn step(&mut self, world: &mut World) {
        self.duck(world);
        self.sync(world);
        self.clear_away();
        self.fasten(world);
        self.apply_pushes(world);
        self.drive(world);
        self.walk(world);
        self.steer();
        let parameters = self.parameters();
        let state = &mut *self.state;
        let listener = Listener::default();
        self.work.pipeline.step(
            inward(if self.gravity.is_finite() { self.gravity } else { Point::ZERO }),
            &parameters,
            &mut state.islands,
            &mut state.broad,
            &mut state.narrow,
            &mut state.bodies,
            &mut state.colliders,
            &mut state.joints,
            &mut self.work.multibodies,
            &mut self.work.soft,
            &mut self.work.ccd,
            &Rules(parameters.length_unit),
            &listener,
        );
        self.end_pushes();
        self.write_back(world);
        self.take_events(listener);
        self.break_joints(world);
    }

    /// Let a step pass in which everything stands still, as in a short pause after a blow. The events of the last step
    /// are over then.
    pub fn rest(&mut self) {
        self.state.events.clear();
    }

    /// Kinematic bodies go to where the game has put them.
    fn drive(&mut self, world: &mut World) {
        let driven = |link: &Link| link.body.as_ref().is_some_and(|body| body.kind == BodyKind::Kinematic);
        // First all by their own velocity, because one can be attached to another.
        for link in self.state.links.iter_mut().flatten().filter(|link| driven(link) && link.rigid.is_some()) {
            let body = link.body.as_ref().expect("it is driven");
            if body.velocity == Point::ZERO && body.spin == Spin::default() {
                continue;
            }
            // `adopt` has told of it, and that it counts as 0.
            if !(body.velocity.is_finite() && spin_is_finite(body.spin)) {
                continue;
            }
            let entity = Entity::from_bits(link.entity);
            let (pose, _) = super::sync::global(world, entity);
            let next = advance(&pose, body.velocity, body.spin, Self::SECONDS);
            if !super::shape::is_near(next.translation) {
                continue;
            }
            link.place = super::sync::seen_from_parent(world, entity, &next, link.place);
            world.insert(entity, link.place);
        }
        let far = 2. * self.unit;
        let state = &mut *self.state;
        for link in state.links.iter_mut().flatten().filter(|link| driven(link)) {
            let Some(rigid) = link.rigid.and_then(|handle| state.bodies.get(handle)) else { continue };
            let (pose, _) = super::sync::global(world, Entity::from_bits(link.entity));
            link.pose = pose;
            if pose == *rigid.position() && pose == *rigid.next_position() {
                continue;
            }
            let jump = pose.translation.distance(rigid.translation()) > far;
            let rigid = state.bodies.get_mut(link.rigid.expect("it was found")).expect("it was found");
            if jump {
                rigid.set_position(pose, true);
            } else {
                rigid.set_next_kinematic_position(pose);
            }
        }
    }

    fn write_back(&mut self, world: &mut World) {
        let state = &mut *self.state;
        for link in state.links.iter_mut().flatten() {
            let Some(Body { kind: BodyKind::Dynamic, .. }) = &link.body else { continue };
            let Some(rigid) = link.rigid.and_then(|handle| state.bodies.get(handle)) else { continue };
            let awake = !rigid.is_sleeping();
            if !awake && !link.awake {
                continue;
            }
            link.awake = awake;
            let entity = Entity::from_bits(link.entity);
            let velocity = rigid.linvel();
            if !(rigid.position().is_finite() && velocity.is_finite() && spin_is_finite(spin_outward(rigid.angvel()))) {
                // Nothing good can come from such numbers. Start again where it was.
                let rigid = state.bodies.get_mut(link.rigid.expect("it was found")).expect("it was found");
                rigid.set_position(link.pose, true);
                rigid.set_linvel(Vector::ZERO, true);
                rigid.set_angvel(spin_inward(Spin::default()), true);
                let cause = "it moved out of all numbers, so it was stopped";
                state.problems.push(
                    link.problem(cause, "look for huge pushes, or for masses that differ by more than 1000 times"),
                );
                continue;
            }
            link.pose = *rigid.position();
            link.place = super::sync::seen_from_parent(world, entity, &link.pose, link.place);
            world.insert(entity, link.place);
            if let (Some(body), Some(seen)) = (world.get_mut::<Body>(entity), &mut link.body) {
                body.velocity = outward(velocity);
                body.spin = spin_outward(rigid.angvel());
                (seen.velocity, seen.spin) = (body.velocity, body.spin);
            }
        }
    }

    /// Give the triangles for shapes of the kind `Model`. The same name again replaces it, also
    /// for those that are there already. It is part of the save.
    pub fn add_model(&mut self, name: &str, points: Vec<Point>, triangles: Vec<[u32; 3]>) {
        let mut hash = StateHash::new();
        crate::codec::hash(&(&points, &triangles), &mut hash);
        let hash = hash.finish();
        if self.state.models.get(name).is_none_or(|known| known.hash != hash) {
            self.state.models.insert(name.to_owned(), Model { points, triangles, hash });
            // Look at every collider again.
            self.state
                .links
                .iter_mut()
                .flatten()
                .flat_map(|link| &mut link.collider)
                .for_each(|outfit| outfit.glance = 0);
        }
    }

    /// The entity's link, if the physics has something for it.
    pub(super) fn link(&self, entity: Entity) -> Option<&Link> {
        self.state.links.get(entity.index())?.as_deref().filter(|link| link.entity == entity.to_bits())
    }
    pub(super) fn rigid(&self, entity: Entity) -> Option<&RigidBody> {
        self.state.bodies.get(self.link(entity)?.rigid?)
    }

    /// Whether a body rests. It costs nothing until something wakes it.
    pub fn is_asleep(&self, entity: Entity) -> bool {
        self.rigid(entity).is_some_and(RigidBody::is_sleeping)
    }
    /// In kilograms, with all of its colliders. 0 for what never moves.
    pub fn mass(&self, entity: Entity) -> f32 {
        self.rigid(entity).filter(|rigid| rigid.is_dynamic()).map_or(0., RigidBody::mass)
    }
    /// How far a hinge has turned in degrees, or a slider has moved, since the start.
    pub fn joint_position(&self, entity: Entity) -> Option<f32> {
        self.joint_at(self.link(entity)?)
    }
    /// The bits of layers, for [`Layers::Bits`].
    pub fn layer_bits(&self, layers: impl Into<Layers>) -> u32 {
        self.state.layers.bits(&layers.into())
    }

    /// Everything that could not be done as it was asked, until it is changed.
    pub fn problems(&self) -> Vec<Problem> {
        let state = &self.state;
        let mut all: Vec<_> = state.links.iter().flatten().flat_map(|link| link.problems.iter().cloned()).collect();
        all.extend(state.problems.iter().cloned());
        for name in state.layers.unused() {
            let others = state.layers.names.iter().map(String::as_str).filter(|other| *other != name);
            all.push(Problem {
                entity: "layers".into(),
                cause: format!("something hits the layer `{name}`, but no collider is on it"),
                fix: agentengine_reflect::closest(name, others),
            });
        }
        all
    }

    /// All parts at once, for changes to more than one of them.
    pub(super) fn split(&mut self) -> (&mut State, &mut SoftBodySet) {
        (&mut self.state, &mut self.work.soft)
    }
}

impl Link {
    pub fn new(entity: Entity) -> Self {
        Self {
            entity: entity.to_bits(),
            name: String::new(),
            parent: None,
            place: Place::default(),
            pose: Pose::IDENTITY,
            scale: Vector::ONE,
            body: None,
            collider: None,
            joint: None,
            walks: false,
            rigid: None,
            awake: true,
            fastened: None,
            length: 0.,
            drive: None,
            walker: Default::default(),
            problems: Vec::new(),
        }
    }
    /// Its joint, if it was not broken in the last step.
    pub fn held(&self) -> Option<ImpulseJointHandle> {
        self.fastened.filter(|_| self.joint.is_some())
    }
    pub fn problem(&self, cause: impl Into<String>, fix: impl Into<String>) -> Problem {
        Problem { entity: self.name.clone(), cause: cause.into(), fix: fix.into() }
    }
}
