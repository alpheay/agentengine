//! Characters: they slide along what they hit instead of bouncing. Rapier only gives the casts.
//!
//! A step of a character: out of what has moved into it, along with the ground, sideways with walls
//! and steps, then up or down. A small gap to everything keeps the casts reliable.
use super::Character;
use super::dim::*;
use super::events::one_way;
use super::physics::{Physics, State};
use super::sync::{global, seen_from_parent};
use agentengine_core::math::real;
use agentengine_world::{Entity, World};
use rapier::geometry::{Collider as Solid, Shape as Form};
use rapier::parry::query::{Ray, ShapeCastOptions};
use serde::{Deserialize, Serialize};

/// What a character remembers from step to step beside its component.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Walker {
    ground: Option<ColliderHandle>,
    /// Away from the ground.
    normal: Vector,
    /// The one-way platform that it falls through.
    through: Option<ColliderHandle>,
}

/// What a cast has hit, after which part of the way.
struct Stop {
    time: f32,
    solid: ColliderHandle,
    point: Vector,
    normal: Vector,
}

/// One character on its way through one step.
struct Way<'a> {
    state: &'a State,
    body: RigidBodyHandle,
    form: &'a dyn Form,
    groups: InteractionGroups,
    /// From the body to the collider.
    offset: Pose,
    pose: Pose,
    up: Vector,
    /// The least upward part of a normal to stand on.
    flat: f32,
    gap: f32,
    unit: f32,
    step_height: f32,
    through: Option<ColliderHandle>,
}

/// Without its part into a wall, and a little away from it so that the next cast is free.
fn slide(motion: Vector, normal: Vector) -> Vector {
    let into = motion.dot(normal);
    if into >= 0. { motion } else { motion - normal * (into * 1.001) }
}
/// Along the ground in the same direction, as seen from above, and as fast.
fn along(motion: Vector, normal: Vector, up: Vector) -> Vector {
    let steep = normal.dot(up);
    if steep < 1e-3 {
        return motion;
    }
    let level = motion - up * motion.dot(up);
    (level - up * (level.dot(normal) / steep)).normalize_or_zero() * motion.length()
}

impl Way<'_> {
    fn solid(&self, handle: ColliderHandle) -> Option<&Solid> {
        self.state.colliders.get(handle)
    }
    fn is_dynamic(&self, solid: &Solid) -> bool {
        solid.parent().and_then(|body| self.state.bodies.get(body)).is_some_and(RigidBody::is_dynamic)
    }
    /// Whether it is nearer to something than this.
    fn is_near(&self, solid: &Solid, distance: f32) -> bool {
        let seen = (self.pose * self.offset).inv_mul(solid.position());
        let dispatcher = self.state.narrow.query_dispatcher();
        dispatcher.distance(&seen, self.form, solid.shape()).is_ok_and(|found| found.distance < distance)
    }
    fn ask<R>(&self, fits: &dyn Fn(ColliderHandle, &Solid) -> bool, ask: impl FnOnce(QueryPipeline) -> R) -> R {
        let State { bodies, colliders, broad, narrow, .. } = self.state;
        let query = QueryFilter::new().exclude_sensors().exclude_rigid_body(self.body).groups(self.groups);
        ask(broad.as_query_pipeline(narrow.query_dispatcher(), bodies, colliders, query.predicate(&fits)))
    }

    /// Go until something is in the way.
    fn go(&mut self, motion: Vector, without: Option<RigidBodyHandle>) -> Option<Stop> {
        if motion.length_squared() < 1e-12 * self.unit * self.unit {
            return None;
        }
        let mut open = Vec::new();
        loop {
            let fits = |handle: ColliderHandle, solid: &Solid| {
                if open.contains(&handle) || (without.is_some() && solid.parent() == without) {
                    return false;
                }
                // A one-way platform is only there for those who are above it and do not rise.
                one_way(solid).is_none_or(|up| {
                    self.through != Some(handle)
                        && motion.dot(up) <= 1e-3 * motion.length()
                        && !self.is_near(solid, self.gap / 4.)
                })
            };
            let options = ShapeCastOptions {
                max_time_of_impact: 1.,
                target_distance: self.gap,
                stop_at_penetration: false,
                compute_impact_geometry_on_penetration: true,
            };
            let from = self.pose * self.offset;
            let found = self.ask(&fits, |ask| ask.cast_shape(&from, motion, self.form, options));
            let Some((solid, hit)) = found else {
                self.pose.translation += motion;
                return None;
            };
            let from_below = |up: Vector| hit.normal1.dot(up) < 0.7;
            if self.solid(solid).and_then(one_way).is_some_and(from_below) {
                open.push(solid);
                continue;
            }
            self.pose.translation += motion * hit.time_of_impact;
            let ahead = motion.normalize();
            // Rapier has no normal for some touching corners. Straight back is right enough.
            let normal = self.keep_off(solid, ahead).or(hit.normal1.try_normalize()).unwrap_or(-ahead);
            return Some(Stop { time: hit.time_of_impact, solid, point: hit.witness1, normal });
        }
    }

    /// A cast stops a little too near or too far. The next one along the same face would then be
    /// stuck at its start, so keep a bit more than the gap. The direction away from it is also
    /// more exact than the one of the cast.
    fn keep_off(&mut self, solid: ColliderHandle, ahead: Vector) -> Option<Vector> {
        let solid = self.solid(solid)?;
        let (wanted, seen) = (1.02 * self.gap, self.pose * self.offset);
        let relative = solid.position().inv_mul(&seen);
        let dispatcher = self.state.narrow.query_dispatcher();
        let contact = dispatcher.contact(&relative, solid.shape(), self.form, wanted).ok()??;
        let away = (solid.position().rotation * contact.normal1).try_normalize()?;
        // Back where it came from, so that nobody creeps down a slope while standing.
        let against = -ahead.dot(away);
        let back = if against > 0.1 { -ahead / against } else { away };
        self.pose.translation += back * (wanted - contact.dist).clamp(0., self.gap);
        Some(away)
    }

    /// The height of its lowest place.
    fn feet(&self) -> f32 {
        let down = -self.up;
        let low = |pose: Pose, form: &dyn Form| {
            let lowest = form.as_support_map().map(|form| form.support_point(&pose, down).dot(self.up));
            lowest.unwrap_or(f32::INFINITY)
        };
        let pose = self.pose * self.offset;
        match self.form.as_compound() {
            Some(all) => all.shapes().iter().map(|(at, form)| low(pose * *at, &**form)).fold(f32::INFINITY, f32::min),
            None => low(pose, self.form),
        }
    }

    /// Whether it can stand there. At the edge of a step the normal of the cast is oblique, so
    /// look at the face behind the edge.
    fn stands(&self, stop: &Stop, feet: f32) -> bool {
        let steep = stop.normal.dot(self.up);
        if steep >= self.flat {
            return true;
        }
        if steep < 0.05 || stop.point.dot(self.up) - feet > self.step_height + self.gap {
            return false;
        }
        let Some(solid) = self.solid(stop.solid) else { return false };
        let inward = (self.up * steep - stop.normal).normalize_or_zero() * (0.02 * self.unit);
        let from = stop.point + inward + self.up * (0.05 * self.unit);
        let face =
            solid.shape().cast_ray_and_get_normal(solid.position(), &Ray::new(from, -self.up), 0.1 * self.unit, true);
        face.is_some_and(|face| face.time_of_impact > 0. && face.normal.dot(self.up) >= self.flat)
    }

    /// Out of everything that has moved into it. Bodies that can give way do so by themselves.
    fn free(&mut self, ground: Option<ColliderHandle>) {
        for _ in 0..4 {
            let seen = self.pose * self.offset;
            let fits = |handle: ColliderHandle, solid: &Solid| {
                !self.is_dynamic(solid) && (one_way(solid).is_none() || ground == Some(handle))
            };
            let dispatcher = self.state.narrow.query_dispatcher();
            let deepest = self.ask(&fits, |ask| {
                let touching = ask.intersect_aabb_conservative(self.form.compute_aabb(&seen));
                let depth = touching.filter_map(|(_, solid)| {
                    let relative = solid.position().inv_mul(&seen);
                    let contact = dispatcher.contact(&relative, solid.shape(), self.form, 0.).ok()??;
                    let away = solid.position().rotation * contact.normal1;
                    (contact.dist < -1e-4 * self.unit).then_some((contact.dist, away))
                });
                depth.min_by(|a, b| a.0.total_cmp(&b.0))
            });
            let Some((depth, away)) = deepest else { return };
            self.pose.translation += away * (self.gap - depth);
        }
    }

    /// The velocity of the ground under its feet.
    fn carried(&self, ground: ColliderHandle) -> Vector {
        let Some(body) = self.solid(ground).and_then(Solid::parent).and_then(|body| self.state.bodies.get(body)) else {
            return Vector::ZERO;
        };
        let place = self.pose.translation;
        let velocity = if body.is_dynamic() {
            body.velocity_at_point(place)
        } else {
            (*body.next_position() * body.position().inverse_transform_point(place) - place) / Physics::SECONDS
        };
        // A pile at rest still trembles.
        if velocity.length() < 0.01 * self.unit { Vector::ZERO } else { velocity }
    }

    /// Over a step: up, on and down again. Without success it stays where it is.
    fn climb(&mut self, left: Vector) -> Option<Vector> {
        let (start, feet, length) = (self.pose, self.feet(), left.length());
        let ahead = left - self.up * left.dot(self.up);
        let ahead = ahead.normalize_or_zero() * length.max(2. * self.gap);
        self.go(self.up * self.step_height, None);
        let raised = (self.pose.translation - start.translation).dot(self.up);
        let before = self.pose.translation;
        self.go(ahead, None);
        let gone = (self.pose.translation - before).length();
        let down = if gone > self.gap / 2. { self.go(-self.up * (raised + self.gap), None) } else { None };
        let higher = (self.pose.translation - start.translation).dot(self.up) > self.gap / 10.;
        if higher && down.is_some_and(|stop| self.stands(&stop, feet)) {
            return Some(left * (1. - gone / length.max(1e-6)).max(0.));
        }
        self.pose = start;
        None
    }
}

impl Physics {
    pub(super) fn walk(&mut self, world: &mut World) {
        for index in 0..self.state.links.len() {
            let Some(link) = self.state.links[index].as_ref().filter(|link| link.walks) else { continue };
            let entity = Entity::from_bits(link.entity);
            let (Some(body), Some(mut character)) = (link.rigid, world.get::<Character>(entity).cloned()) else {
                continue;
            };
            let old = character.clone();
            let mut walker = link.walker.clone();
            let handle = link.collider.as_ref().and_then(|outfit| outfit.handle);
            let handle = handle.filter(|handle| {
                self.state.colliders.get(*handle).is_some_and(|solid| {
                    solid.shape().as_support_map().is_some() || solid.shape().as_compound().is_some()
                })
            });
            let Some(handle) = handle else {
                (character.on_ground, character.ground, character.jump) = (false, None, 0.);
                if character != old {
                    world.insert(entity, character);
                }
                continue;
            };
            let (pose, pushes) = self.go_on(body, handle, &mut character, &mut walker);

            let parameters = self.parameters();
            let state = &mut *self.state;
            for push in pushes {
                push.apply(&mut state.bodies);
            }
            let mut place = None;
            // Without this it would tremble in the last digit when it stands.
            let seen = *state.bodies[body].position();
            let far = pose.translation.distance_squared(seen.translation) > (1e-5 * self.unit).powi(2);
            if far {
                let rigid = &mut state.bodies[body];
                rigid.set_position(pose, true);
                // The next character has to see this one at its new place.
                for handle in rigid.colliders().to_vec() {
                    state.wake_around(handle);
                    let Some(solid) = state.colliders.get_mut(handle) else { continue };
                    let within = solid.position_wrt_parent().copied().unwrap_or(Pose::IDENTITY);
                    solid.set_position(pose * within);
                    let bounds = solid.compute_broad_phase_aabb(&parameters, &state.bodies);
                    state.broad.set_aabb(&parameters, handle, bounds);
                }
                let link = state.links[index].as_ref().expect("it was just there");
                let new = seen_from_parent(world, entity, &pose, link.place);
                world.insert(entity, new);
                place = Some((new, global(world, entity).0));
            }
            let link = state.links[index].as_mut().expect("it was just there");
            link.walker = walker;
            if let Some((place, pose)) = place {
                (link.place, link.pose) = (place, pose);
            }
            if character != old {
                world.insert(entity, character);
            }
        }
    }

    /// Where a character gets to in one step, and what it pushes.
    fn go_on(
        &self,
        body: RigidBodyHandle,
        handle: ColliderHandle,
        character: &mut Character,
        walker: &mut Walker,
    ) -> (Pose, Vec<Blow>) {
        let (state, unit, dt) = (&*self.state, self.unit, Self::SECONDS);
        let solid = &state.colliders[handle];
        let finite = |point: Point| if point.is_finite() { inward(point) } else { Vector::ZERO };
        let up = finite(character.up).try_normalize().unwrap_or(inward(UP));
        let slope = character.max_slope.clamp(0., 89.);
        let mut way = Way {
            state,
            body,
            form: solid.shape(),
            groups: solid.collision_groups(),
            offset: solid.position_wrt_parent().copied().unwrap_or(Pose::IDENTITY),
            pose: *state.bodies[body].position(),
            up,
            flat: real::sincosf(slope.to_radians()).1 - 1e-3,
            gap: 0.01 * unit,
            unit,
            step_height: character.step_height.max(0.),
            through: walker.through,
        };
        let mut blows = Vec::new();
        let flies = character.gravity_scale == 0.;
        walker.ground = walker.ground.filter(|ground| character.on_ground && !flies && way.solid(*ground).is_some());
        way.free(walker.ground);
        let ground = walker.ground.and_then(|ground| way.solid(ground));
        if std::mem::take(&mut character.drop) && ground.is_some_and(|ground| one_way(ground).is_some()) {
            way.through = walker.ground.take();
        } else if way
            .through
            .is_none_or(|platform| way.solid(platform).is_none_or(|platform| !way.is_near(platform, 3. * way.gap)))
        {
            way.through = None;
        }
        let stood = walker.ground.is_some();

        // Along with the ground, which is still at its old place.
        let carried = walker.ground.map_or(Vector::ZERO, |ground| way.carried(ground));
        let platform = walker.ground.and_then(|ground| way.solid(ground)).and_then(Solid::parent);
        if let Some(stop) = way.go(carried * dt, platform) {
            let left = slide(carried * dt * (1. - stop.time), stop.normal);
            way.go(left, platform);
        }

        let velocity = finite(character.velocity);
        let wanted = finite(character.walk);
        let fall = inward(self.gravity).length() * character.gravity_scale;
        let mut rise = velocity.dot(up);
        let mut level = velocity - up * rise;
        let rate = if stood || flies { character.acceleration } else { character.air_acceleration }.max(0.) * dt;
        let jump = std::mem::take(&mut character.jump);
        if flies {
            let climb = wanted.dot(up);
            rise += (climb - rise).clamp(-rate, rate);
        } else if stood {
            rise = if jump > 0. && jump.is_finite() { jump } else { rise.max(0.) };
        }
        let wanted = wanted - up * wanted.dot(up);
        level += (wanted - level).clamp_length_max(rate);
        let leaves = !stood || rise > 0.;
        character.wall = None;

        // Sideways.
        let meant = level;
        let mut left = level * dt;
        if !leaves {
            left = along(left, walker.normal, up);
        }
        let before = way.pose.translation;
        let mut last = None;
        for _ in 0..6 {
            let feet = way.feet();
            let Some(stop) = way.go(left, None) else { break };
            left *= 1. - stop.time;
            if stop.normal.dot(up) >= way.flat {
                left = if leaves { slide(left, stop.normal) } else { along(left, stop.normal, up) };
                continue;
            }
            let pushed = way.solid(stop.solid).is_some_and(|solid| way.is_dynamic(solid));
            // How fast it can go on behind what it pushes.
            let mut follows = 0.;
            if pushed {
                let (blow, speed) = Blow::push(&stop, state, up, meant, character.push * dt);
                blows.push(blow);
                follows = speed;
            }
            if !leaves
                && stop.point.dot(up) - feet <= way.step_height + way.gap
                && let Some(rest) = way.climb(left)
            {
                left = rest;
                continue;
            }
            // A wall does not lead up or down, however oblique it is.
            let wall = (stop.normal - up * stop.normal.dot(up)).try_normalize().unwrap_or(stop.normal);
            character.wall = Some(outward(wall));
            left = match last {
                Some(last) if slide(left, wall).dot(last) < 0. => crease(left, last, wall),
                _ => slide(left, wall),
            };
            level = slide(level + wall * follows, wall) - wall * follows;
            last = Some(wall);
            if left.dot(meant) <= 0. {
                break;
            }
        }

        // Up and down.
        let mut stop = None;
        let feet = way.feet();
        if !leaves {
            let gone = way.pose.translation - before;
            let gone = (gone - up * gone.dot(up)).length();
            let (sin, cos) = real::sincosf(slope.to_radians());
            let down = character.snap.max(0.).max(gone * sin / cos) + 2. * way.gap;
            let start = way.pose;
            stop = way.go(-up * down, None).filter(|stop| way.stands(stop, feet));
            if stop.is_none() {
                way.pose = start;
            }
        } else {
            let mut left = up * (rise * dt - if flies { 0. } else { fall * dt * dt / 2. });
            rise -= if flies { 0. } else { fall * dt };
            for _ in 0..4 {
                let Some(hit) = way.go(left, None) else { break };
                if !flies && left.dot(up) <= 0. && way.stands(&hit, way.feet()) {
                    stop = Some(hit);
                    break;
                }
                let velocity = slide(level + up * rise, hit.normal);
                rise = velocity.dot(up);
                level = velocity - up * rise;
                left = slide(left * (1. - hit.time), hit.normal);
            }
        }

        let landed = stop.is_some() && !stood;
        if let Some(stop) = &stop {
            rise = 0.;
            walker.normal = if stop.normal.dot(up) >= way.flat { stop.normal } else { up };
            if landed {
                let carried = way.carried(stop.solid);
                level -= carried - up * carried.dot(up);
            }
            let moved = walker.ground != Some(stop.solid) || (way.pose.translation - before).length() > 1e-4 * unit;
            blows.extend(Blow::weight(stop, state, up, character.mass, fall * dt, moved));
        } else if stood {
            // It takes the velocity of the ground along.
            rise += carried.dot(up);
            level += carried - up * carried.dot(up);
        }
        walker.ground = stop.map(|stop| stop.solid);
        walker.through = way.through;
        character.on_ground = walker.ground.is_some();
        let owner = |solid: &Solid| Entity::from_bits(solid.user_data as u64);
        character.ground = walker.ground.and_then(|ground| way.solid(ground)).map(owner);
        character.velocity = outward(level + up * rise);
        (way.pose, blows)
    }
}

/// What a character does to a body.
struct Blow {
    body: RigidBodyHandle,
    at: Vector,
    impulse: Vector,
    /// At once, or little by little like a weight.
    sudden: bool,
}

impl Blow {
    fn body<'a>(stop: &Stop, state: &'a State) -> Option<(RigidBodyHandle, &'a RigidBody)> {
        let handle = state.colliders.get(stop.solid)?.parent()?;
        Some((handle, state.bodies.get(handle)?))
    }
    /// Until the body is as fast as the character, but not harder than it can. Also how fast the
    /// body then goes away.
    fn push(stop: &Stop, state: &State, up: Vector, meant: Vector, most: f32) -> (Self, f32) {
        let (body, rigid) = Self::body(stop, state).expect("only a body gives way");
        let ahead = (up * stop.normal.dot(up) - stop.normal).normalize_or_zero();
        let speed = rigid.velocity_at_point(stop.point).dot(ahead);
        let missing = (meant.dot(ahead) - speed).max(0.);
        // At the height of its middle, so that it slides instead of falling over.
        let at = stop.point + up * (rigid.center_of_mass() - stop.point).dot(up);
        let impulse = (missing * rigid.mass()).min(most.max(0.));
        (Self { body, at, impulse: ahead * impulse, sudden: true }, (speed + impulse / rigid.mass()).max(0.))
    }
    /// On what it stands. Something at rest is already used to it.
    fn weight(stop: &Stop, state: &State, up: Vector, mass: f32, fall: f32, moved: bool) -> Option<Self> {
        let (body, rigid) = Self::body(stop, state)?;
        if !rigid.is_dynamic() || (rigid.is_sleeping() && !moved) {
            return None;
        }
        // Far more than the body itself would only shake it.
        let mass = mass.clamp(0., 5. * rigid.mass());
        Some(Self { body, at: stop.point, impulse: -up * (mass * fall), sudden: false })
    }
    fn apply(self, bodies: &mut RigidBodySet) {
        if self.impulse != Vector::ZERO
            && let Some(rigid) = bodies.get_mut(self.body)
        {
            // Waking what is awake would keep it from ever coming to rest.
            let asleep = rigid.is_sleeping();
            if self.sudden {
                rigid.apply_impulse_at_point(self.impulse, self.at, asleep);
            } else {
                rigid.add_force_at_point(self.impulse / Physics::SECONDS, self.at, asleep);
            }
        }
    }
}
