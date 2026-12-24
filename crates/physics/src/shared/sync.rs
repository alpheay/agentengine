//! Takes over what the game has changed in the world: compares each entity with how it was last
//! seen. Nothing here may depend on more than the two, so that a loaded save goes on in the same way.
use super::dim::*;
use super::physics::{Link, Outfit, Physics, State};
use super::shape::{build, is_near, scaled};
use super::{Body, Character, Collider, Joint, Shape};
use crate::common::BodyKind;
use agentengine_reflect::{Reflect, StateHash};
use agentengine_world::{Entity, World};
use rapier::geometry::Collider as Solid;
use std::collections::BTreeSet;

fn own(world: &World, entity: Entity) -> Place {
    world.get::<Place>(entity).copied().unwrap_or_default()
}

/// Where an entity is in the world with all of its parents, and its scale there.
pub(super) fn global(world: &World, entity: Entity) -> (Pose, Vector) {
    let place = own(world, entity);
    let Some(mut above) = world.parent(entity) else { return (pose_of(&place), inward(place.scale)) };
    let mut all = place.matrix();
    loop {
        all = own(world, above).matrix() * all;
        match world.parent(above) {
            Some(next) => above = next,
            None => return split(all),
        }
    }
}

/// The transform with which an entity is at a pose in the world.
pub(super) fn seen_from_parent(world: &World, entity: Entity, pose: &Pose, mut place: Place) -> Place {
    let Some(parent) = world.parent(entity) else {
        put(&mut place, pose);
        return place;
    };
    let (above, scale) = global(world, parent);
    let (local, _) = split(matrix(&above, scale).affine_inverse() * matrix(pose, Vector::ONE));
    // A parent with a scale of 0 has no inside.
    if local.is_finite() {
        put(&mut place, &local);
    }
    place
}

/// Where an entity is seen from one above it, and its scale in the world. Only what is between
/// the two counts, so it stays the same to the last digit while they move together.
pub(super) fn relative(world: &World, entity: Entity, carrier: Entity) -> (Pose, Vector) {
    let (_, scale) = global(world, carrier);
    if entity == carrier {
        return (Pose::IDENTITY, scale);
    }
    let place = own(world, entity);
    let mut above = world.parent(entity);
    if above == Some(carrier) && scale == Vector::ONE {
        return (pose_of(&place), inward(place.scale));
    }
    let mut all = place.matrix();
    while let Some(next) = above.filter(|next| *next != carrier) {
        all = own(world, next).matrix() * all;
        above = world.parent(next);
    }
    split(matrix(&Pose::IDENTITY, scale) * all)
}

/// All that decides how a collider is, but not its shape.
fn look(collider: &Collider) -> u64 {
    let mut hash = StateHash::new();
    collider.each_part(&mut |part| {
        if part.key != "shape" {
            part.item.hash_state(&mut hash);
        }
    });
    hash.finish()
}

/// The shape. With `glance` only a few of many points, to notice another level at once.
pub(super) fn figure(shape: &Shape, glance: bool) -> u64 {
    let mut hash = StateHash::new();
    let mut points = |points: &[Point]| {
        hash.word(points.len() as u64);
        let step = if glance { points.len().div_ceil(16).max(1) } else { 1 };
        points.iter().step_by(step).chain(points.last()).for_each(|point| point.hash_state(&mut hash));
    };
    match shape {
        Shape::Hull { points: list } => points(list),
        Shape::Mesh { points: list, triangles } if glance => {
            points(list);
            hash.word(triangles.len() as u64);
            triangles.last().hash_state_of(&mut hash);
        }
        Shape::Heights { heights, .. } if glance => {
            hash.word(heights.len() as u64);
            heights.iter().step_by(heights.len().div_ceil(32).max(1)).for_each(|height| hash.float32(*height));
        }
        other => other.hash_state(&mut hash),
    }
    hash.finish()
}

trait HashOption {
    fn hash_state_of(&self, hash: &mut StateHash);
}
impl HashOption for Option<&[u32; 3]> {
    fn hash_state_of(&self, hash: &mut StateHash) {
        self.iter().for_each(|triangle| triangle.hash_state(hash));
    }
}

/// Things to do after all entities were looked at.
#[derive(Default)]
struct Later {
    /// Bodies whose mass has to be shared out again.
    heavy: BTreeSet<usize>,
    /// What questions have to see at its new place before the next step.
    bodies: Vec<RigidBodyHandle>,
    colliders: Vec<ColliderHandle>,
}

impl Physics {
    /// Take over what has changed in the world without simulating. [`step`](Self::step) does it by
    /// itself. Call it when a question has to see something that was made in the same step.
    ///
    /// Joints and bodies that are gone wait in the state for the step: Rapier keeps a list of such
    /// changes that it does not save, so a save made here would lose them.
    pub fn sync(&mut self, world: &mut World) {
        let careful = self.colliders_seen != Some(world.version::<Collider>());
        let (todo, gone) = self.compare(world, careful);
        gone.into_iter().for_each(|index| self.forget(index));
        let mut later = Later::default();
        todo.iter().for_each(|entity| self.adopt(world, *entity, &mut later));
        todo.iter().for_each(|entity| self.dress(world, *entity, careful, &mut later));
        for index in std::mem::take(&mut later.heavy) {
            self.weigh(index);
        }
        self.colliders_seen = Some(world.version::<Collider>());

        let gravity = inward(self.gravity);
        let parameters = self.parameters();
        let State { bodies, colliders, islands, broad, felt, .. } = &mut *self.state;
        if *felt != gravity && gravity.is_finite() {
            *felt = gravity;
            let all: Vec<_> = bodies.iter().map(|(handle, _)| handle).collect();
            all.into_iter().for_each(|handle| islands.wake_up(bodies, handle, true));
        }
        for body in later.bodies {
            later.colliders.extend(bodies.get(body).into_iter().flat_map(|body| body.colliders()));
        }
        for handle in later.colliders {
            let Some(solid) = colliders.get_mut(handle) else { continue };
            if let (Some(body), Some(offset)) = (solid.parent(), solid.position_wrt_parent().copied()) {
                solid.set_position(*bodies[body].position() * offset);
            }
            let bounds = solid.compute_broad_phase_aabb(&parameters, bodies);
            broad.set_aabb(&parameters, handle, bounds);
        }
    }

    /// Remove what `sync` has left for the step.
    pub(super) fn clear_away(&mut self) {
        let multibodies = &mut self.work.multibodies;
        let (state, soft) = (&mut *self.state, &mut self.work.soft);
        for joint in std::mem::take(&mut state.loose) {
            state.joints.remove(joint, true);
        }
        for body in std::mem::take(&mut state.gone) {
            let (islands, colliders, joints) = (&mut state.islands, &mut state.colliders, &mut state.joints);
            state.bodies.remove(body, islands, colliders, joints, multibodies, soft, true);
        }
    }

    /// The entities that differ from how they were last seen, and the places of those that are gone.
    fn compare(&self, world: &mut World, careful: bool) -> (Vec<Entity>, Vec<usize>) {
        type Parts<'a> =
            (Option<&'a Place>, Option<&'a Body>, Option<&'a Collider>, Option<&'a Joint>, Option<&'a Character>);
        let links = &self.state.links;
        let (mut todo, mut gone, mut next) = (Vec::new(), Vec::new(), 0);
        let there = |index: usize| links.get(index).is_some_and(Option::is_some);
        world.each::<Parts>(|entity, (place, body, collider, joint, character)| {
            let index = entity.index();
            // The indices that were left out have no entity.
            gone.extend((next..index).filter(|index| there(*index)));
            next = index + 1;
            let any = body.is_some() || collider.is_some() || joint.is_some() || character.is_some();
            let Some(link) = links.get(index).and_then(Option::as_deref) else {
                return if any {
                    todo.push(entity)
                };
            };
            if link.entity != entity.to_bits() || !any {
                gone.push(index);
                return if any {
                    todo.push(entity)
                };
            }
            let suits = |collider: &Collider| {
                link.collider.as_ref().is_some_and(|outfit| {
                    outfit.glance == figure(&collider.shape, true)
                        && outfit.look == look(collider)
                        && (!careful || outfit.shape == self.full_figure(&collider.shape))
                })
            };
            let same = place == Some(&link.place)
                && body == link.body.as_ref()
                && joint == link.joint.as_ref()
                && character.is_some() == link.walks
                && collider.map_or(link.collider.is_none(), suits)
                // Those above it can have moved.
                && link.parent.is_none();
            if !same {
                todo.push(entity);
            }
        });
        gone.extend((next..links.len()).filter(|index| there(*index)));
        for link in links.iter().flatten().filter(|link| link.parent.is_none()) {
            let entity = Entity::from_bits(link.entity);
            let name = world.name(entity);
            if world.parent(entity).is_some() || name.is_some_and(|name| name != link.name) {
                todo.push(entity);
            }
        }
        todo.sort_unstable();
        todo.dedup();
        (todo, gone)
    }

    fn full_figure(&self, shape: &Shape) -> u64 {
        let model = match shape {
            Shape::Model { name, .. } => self.state.models.get(name).map_or(0, |model| model.hash),
            _ => 0,
        };
        figure(shape, false) ^ model
    }

    /// Remove all that stands for an entity.
    fn forget(&mut self, index: usize) {
        let (state, soft) = self.split();
        let Some(link) = state.links[index].take() else { return };
        state.loose.extend(link.fastened);
        if let Some(handle) = link.collider.as_ref().and_then(|outfit| outfit.handle) {
            state.wake_around(handle);
            state.colliders.remove(handle, &mut state.islands, &mut state.bodies, soft, true);
        }
        if let Some(handle) = link.rigid {
            state.remove_body(handle, soft);
        }
    }

    /// The body of an entity and its place.
    fn adopt(&mut self, world: &mut World, entity: Entity, later: &mut Later) {
        let index = entity.index();
        let gravity_scale = |walks: bool, body: &Body| if walks { 0. } else { body.gravity_scale };
        let (state, soft) = self.split();
        if state.links.len() <= index {
            state.links.resize_with(index + 1, || None);
        }
        let known = state.links[index].take();
        let new = known.is_none();
        let mut link = known.unwrap_or_else(|| Box::new(Link::new(entity)));
        link.problems.clear();
        link.name = world.label(entity);
        if !world.has::<Place>(entity) {
            world.insert(entity, Place::default());
        }
        let place = own(world, entity);
        let parent = world.parent(entity).map(Entity::to_bits);
        let moved = new || parent != link.parent || place != link.place;
        link.parent = parent;
        link.place = place;
        let (mut pose, scale) = global(world, entity);
        if !(place_is_finite(&place) && pose.is_finite() && is_near(pose.translation) && scale.is_finite()) {
            let fix = "check how the transform is calculated; until then the physics keeps the old place";
            let cause = "its transform is too far away or has a value that is not a number";
            link.problems.push(link.problem(cause, fix));
            pose = link.pose;
        } else {
            link.scale = scale;
        }

        let walks = world.has::<Character>(entity);
        let body = world.get::<Body>(entity).cloned();
        if walks && body.is_some() {
            let fix = "remove the body: a character moves by itself";
            link.problems.push(link.problem("it has a character and a body", fix));
        }
        let kind = if walks { Some(BodyKind::Kinematic) } else { body.as_ref().map(|body| body.kind) };
        link.walks = walks;
        if kind.is_none()
            && let Some(handle) = link.rigid.take()
        {
            state.remove_body(handle, soft);
        }
        if let Some(kind) = kind {
            let handle = *link.rigid.get_or_insert_with(|| {
                state.bodies.insert(RigidBodyBuilder::fixed().pose(pose).user_data(entity.to_bits().into()))
            });
            let rigid = &mut state.bodies[handle];
            let kind = match kind {
                BodyKind::Dynamic => RigidBodyType::Dynamic,
                BodyKind::Kinematic => RigidBodyType::KinematicPositionBased,
                BodyKind::Fixed => RigidBodyType::Fixed,
            };
            if rigid.body_type() != kind {
                rigid.set_body_type(kind, true);
                later.heavy.insert(index);
                link.awake = true;
            }
            if let Some(now) = &body
                && link.body != body
            {
                // Whatever has changed, let it show what it does.
                rigid.wake_up(true);
                let was = link.body.as_ref();
                let still = Point::ZERO;
                let velocity = if now.velocity.is_finite() { now.velocity } else { still };
                let spin = if spin_is_finite(now.spin) { now.spin } else { Spin::default() };
                if velocity != now.velocity || spin != now.spin {
                    let fix = "check how the velocity is calculated; until then it counts as 0";
                    link.problems.push(link.problem("the velocity of its body is not a number", fix));
                }
                if kind == RigidBodyType::Dynamic {
                    let locks = was.is_none_or(|was| was.lock != now.lock);
                    let (free, turn) = unlocked(now, velocity, spin);
                    if locks || was.map_or(still, |was| was.velocity) != velocity {
                        rigid.set_linvel(inward(free), true);
                    }
                    if locks || was.map_or(Spin::default(), |was| was.spin) != spin {
                        rigid.set_angvel(spin_inward(turn), true);
                    }
                }
                rigid.set_gravity_scale(gravity_scale(walks, now), true);
                rigid.set_linear_damping(now.damping.max(0.));
                rigid.set_angular_damping(now.spin_damping.max(0.));
                rigid.set_locked_axes(locked(now), true);
                rigid.enable_ccd(now.continuous);
                let rest = rigid.activation_mut();
                let (slow, turning) = if now.can_sleep {
                    (
                        RigidBodyActivation::default_normalized_linear_threshold(),
                        RigidBodyActivation::default_angular_threshold(),
                    )
                } else {
                    (-1., -1.)
                };
                (rest.normalized_linear_threshold, rest.angular_threshold) = (slow, turning);
                if was.is_none_or(|was| was.mass != now.mass || was.density != now.density) {
                    later.heavy.insert(index);
                }
                link.awake = true;
            }
            match kind {
                RigidBodyType::Dynamic if !moved => {
                    // Those above it moved. A body is where the world is: only its transform changes.
                    let place = seen_from_parent(world, entity, rigid.position(), place);
                    if place != link.place {
                        link.place = place;
                        world.insert(entity, place);
                    }
                }
                // `drive` brings it there in the next step, so that it pushes what is in its way.
                RigidBodyType::KinematicPositionBased if !walks && !new => {}
                _ if moved || pose != link.pose => {
                    rigid.set_position(pose, true);
                    link.pose = pose;
                    link.awake = true;
                    later.bodies.push(handle);
                    let solids = rigid.colliders().to_vec();
                    solids.into_iter().for_each(|solid| state.wake_around(solid));
                }
                _ => {}
            }
        }
        link.body = body;
        if link.rigid.is_none() {
            link.pose = pose;
        }
        self.state.links[index] = Some(link);
    }

    /// The nearest body at or above an entity.
    pub(super) fn carrier(&self, world: &World, entity: Entity) -> Option<Entity> {
        let mut next = Some(entity);
        while let Some(entity) = next {
            if self.link(entity).is_some_and(|link| link.rigid.is_some()) {
                return Some(entity);
            }
            next = world.parent(entity);
        }
        None
    }

    /// The collider of an entity.
    fn dress(&mut self, world: &mut World, entity: Entity, careful: bool, later: &mut Later) {
        let carrier = self.carrier(world, entity);
        let rigid = carrier.and_then(|carrier| self.link(carrier)?.rigid);
        let index = entity.index();
        let Some(mut link) = self.state.links[index].take() else { return };
        if link.walks && !world.has::<Collider>(entity) {
            world.insert(entity, Collider::capsule(0.35 * self.unit, 1.8 * self.unit));
        }
        let mut outfit = link.collider.take();
        if let Some(collider) = world.get::<Collider>(entity) {
            let place = carrier.map_or_else(|| (link.pose, link.scale), |carrier| relative(world, entity, carrier));
            link.collider = Some(self.fit(&mut link, collider, outfit.take(), (carrier, rigid), place, careful, later));
        }
        // It has no collider any more.
        if let Some(old) = outfit {
            self.undress(&old, later);
        }
        self.state.links[index] = Some(link);
    }

    fn undress(&mut self, outfit: &Outfit, later: &mut Later) {
        later.heavy.extend(outfit.carrier.map(|carrier| Entity::from_bits(carrier).index()));
        let (state, soft) = self.split();
        if let Some(handle) = outfit.handle {
            state.wake_around(handle);
            state.colliders.remove(handle, &mut state.islands, &mut state.bodies, soft, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fit(
        &mut self,
        link: &mut Link,
        collider: &Collider,
        old: Option<Outfit>,
        (carrier, rigid): (Option<Entity>, Option<RigidBodyHandle>),
        (seen, scale): (Pose, Vector),
        careful: bool,
        later: &mut Later,
    ) -> Outfit {
        let (within, scale) = scaled(scale, &offset(collider));
        let pose = seen * within;
        let glance = figure(&collider.shape, true);
        let carrier_bits = carrier.map(Entity::to_bits);
        let shape = match &old {
            Some(old) if old.glance == glance && !careful => old.shape,
            _ => self.full_figure(&collider.shape),
        };
        let mut outfit = Outfit { glance, shape, look: look(collider), scale, carrier: carrier_bits, handle: None };
        let known = |handle: &ColliderHandle| self.state.colliders.contains(*handle);
        let handle = old.as_ref().and_then(|old| old.handle).filter(known);
        // A collider cannot go over to another body.
        let handle = match &old {
            Some(old) if old.carrier != carrier_bits => {
                self.undress(old, later);
                None
            }
            _ => handle,
        };
        let refuse = |this: &mut Self, link: &mut Link, cause: String, fix: String, later: &mut Later| {
            link.problems.push(link.problem(cause, fix));
            this.undress(&Outfit { handle, ..outfit.clone() }, later);
        };
        if !(pose.is_finite() && is_near(pose.translation) && scale.is_finite()) {
            let fix = "check how its offset and transform are calculated".to_owned();
            refuse(self, link, "the place of its collider is too far away or not a number".into(), fix, later);
            return outfit;
        }

        let shaped = old.as_ref().is_some_and(|old| old.shape == shape && old.scale == scale);
        let made = match build_if(handle.is_none() || !shaped, || build(&collider.shape, scale, &self.state.models)) {
            Ok(made) => made,
            Err((cause, fix)) => {
                refuse(self, link, cause, fix, later);
                return outfit;
            }
        };
        let kind = rigid.map_or(RigidBodyType::Fixed, |rigid| self.state.bodies[rigid].body_type());
        if is_hollow(&collider.shape) && !collider.sensor {
            if link.walks {
                let fix = "give it a capsule, a box or a hull";
                link.problems.push(link.problem("a character cannot walk with a hollow shape", fix));
            } else if kind == RigidBodyType::Dynamic {
                let fix =
                    "use a hull, or attached entities with simple colliders: others get stuck inside a hollow shape";
                link.problems.push(link.problem("its body moves, but the shape is hollow", fix));
            }
        }
        let mut bits = |layers| {
            self.state.layers.learn(layers).unwrap_or_else(|name| {
                let fix = "use fewer names: there can be 32";
                link.problems.push(link.problem(format!("there is no place for the layer `{name}`"), fix));
                0
            })
        };
        let (on, hits) = (bits(&collider.layers), bits(&collider.hits));
        self.state.layers.used |= on;

        let state = &mut *self.state;
        let fresh = handle.is_none();
        let handle = handle.unwrap_or_else(|| {
            let solid = ColliderBuilder::new(made.clone().expect("a new collider has a new shape")).density(0.);
            match rigid {
                Some(rigid) => state.colliders.insert_with_parent(solid.position(pose), rigid, &mut state.bodies),
                None => state.colliders.insert(solid.position(pose)),
            }
        });
        outfit.handle = Some(handle);
        let changed = fresh || !shaped || old.as_ref().is_none_or(|old| old.look != outfit.look);
        let solid = state.colliders.get_mut(handle).expect("it was just found or made");
        let place = solid.position_wrt_parent().unwrap_or(solid.position());
        let moved = old.is_some() && *place != pose;
        if moved && rigid.is_some() {
            solid.set_position_wrt_parent(pose);
        } else if moved {
            solid.set_position(pose);
        }
        if changed {
            // Also when only the friction is new: Rapier keeps that of a contact until the shape changes.
            let made = made.unwrap_or_else(|| solid.shared_shape().clone());
            solid.set_shape(made);
            dress_solid(solid, collider, link, (on, hits));
        }
        if changed || moved {
            later.colliders.push(handle);
            later.heavy.extend(carrier.map(Entity::index));
            state.wake_around(handle);
        }
        outfit
    }

    /// Share the mass of a body out over its colliders.
    fn weigh(&mut self, index: usize) {
        let unit = self.unit;
        let state = &mut *self.state;
        let Some(link) = state.links.get_mut(index).and_then(Option::as_deref_mut) else { return };
        let Some(rigid) = link.rigid.and_then(|handle| state.bodies.get_mut(handle)) else { return };
        let Some(body) = link.body.as_ref().filter(|_| rigid.is_dynamic()) else { return };
        let mut volumes = Vec::new();
        let mut radius = 0f32;
        for handle in rigid.colliders() {
            let solid = &state.colliders[*handle];
            let hollow = solid.shape().as_composite_shape().is_some() && solid.shape().as_compound().is_none();
            let volume = if solid.is_sensor() || hollow { 0. } else { solid.shape().mass_properties(1.).mass() };
            volumes.push((*handle, volume));
            radius = radius.max(solid.shape().compute_local_bounding_sphere().radius);
        }
        let volume: f32 = volumes.iter().map(|(_, volume)| volume).sum();
        let sane = |value: f32| value.is_finite() && value > 0.;
        let given = body.density.unwrap_or(body.mass);
        let given = if sane(given) {
            given
        } else {
            link.problems.push(link.problem(format!("a mass of {given} is not possible"), "give it a mass above 0"));
            1.
        };
        let solid = sane(volume);
        let density = if !solid { 0. } else { body.density.map_or(given / volume, |_| given) };
        for (handle, volume) in volumes {
            let density = if volume > 0. { density } else { 0. };
            if state.colliders[handle].density() != density {
                state.colliders.get_mut(handle).expect("it is there").set_density(density);
            }
        }
        let radius = if radius > 0. { radius } else { unit / 2. };
        let extra = if solid { MassProperties::default() } else { like_a_ball(given, radius) };
        rigid.set_additional_mass_properties(extra, true);
        rigid.recompute_mass_properties_from_colliders(&state.colliders);
    }
}

/// `None` when it is not needed.
fn build_if<T, E>(needed: bool, make: impl FnOnce() -> Result<T, E>) -> Result<Option<T>, E> {
    if needed { make().map(Some) } else { Ok(None) }
}

fn dress_solid(solid: &mut Solid, collider: &Collider, link: &Link, (on, hits): (u32, u32)) {
    let or = |value: f32, instead: f32| if value.is_finite() { value.max(0.) } else { instead };
    solid.set_friction(or(collider.friction, 0.6));
    solid.set_friction_combine_rule(CoefficientCombineRule::GeometricMean);
    solid.set_restitution(or(collider.restitution, 0.));
    solid.set_restitution_combine_rule(CoefficientCombineRule::Max);
    solid.set_sensor(collider.sensor);
    let (on, hits) = (Group::from_bits_retain(on), Group::from_bits_retain(hits));
    solid.set_collision_groups(InteractionGroups::new(on, hits, InteractionTestMode::And));
    solid.set_active_events(ActiveEvents::COLLISION_EVENTS);
    // A sensor notices whatever moves. Scenery does not enter scenery.
    let notices = if collider.sensor || link.walks {
        ActiveCollisionTypes::all() & !ActiveCollisionTypes::FIXED_FIXED
    } else {
        ActiveCollisionTypes::default()
    };
    solid.set_active_collision_types(notices);
    let one_way = if collider.one_way { ActiveHooks::MODIFY_SOLVER_CONTACTS } else { ActiveHooks::empty() };
    solid.set_active_hooks(one_way);
    solid.user_data = u128::from(link.entity) | u128::from(collider.one_way) << 64;
}

impl State {
    /// Its colliders go at once, so that no question finds them.
    fn remove_body(&mut self, handle: RigidBodyHandle, soft: &mut SoftBodySet) {
        for solid in self.bodies.get(handle).map(|body| body.colliders().to_vec()).unwrap_or_default() {
            self.wake_around(solid);
            self.colliders.remove(solid, &mut self.islands, &mut self.bodies, soft, true);
        }
        self.gone.push(handle);
    }

    /// Wake what touches a collider, because it is about to change.
    pub fn wake_around(&mut self, handle: ColliderHandle) {
        for pair in self.narrow.contact_pairs_with(handle) {
            let other = if pair.collider1 == handle { pair.collider2 } else { pair.collider1 };
            if let Some(body) = self.colliders.get(other).and_then(Solid::parent) {
                self.islands.wake_up(&mut self.bodies, body, true);
            }
        }
    }
}
