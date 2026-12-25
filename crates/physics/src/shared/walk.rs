//! Characters: they slide along what they hit instead of bouncing. Rapier only gives the casts.
//!
//! A step of a character: out of what has moved into it, along with the ground, sideways with walls
//! and steps, then up or down. A small gap to everything keeps the casts reliable. Beside a face of many metres they
//! are not: their rounding errors come close to the gap. The ground on which somebody walks then stops them without end,
//! or lets them sink in. Where that is seen, `look_closely` takes the place of the cast.
use super::Character;
use super::dim::*;
use super::events::one_way;
use super::physics::{Physics, State};
use super::sync::{global, seen_from_parent};
use agentengine_core::math::real;
use agentengine_world::{Entity, World};
use rapier::geometry::{Aabb, Collider as Solid, Cuboid, Shape as Form};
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

/// The place of something that is closest to a character, and in which direction that is away from it.
struct Near {
    /// Below 0 it is in there.
    distance: f32,
    point: Vector,
    normal: Vector,
}

/// What a cast has hit, after which part of the way.
struct Stop {
    time: f32,
    solid: ColliderHandle,
    point: Vector,
    normal: Vector,
}

/// One character on its way through one step.
#[derive(Clone, Copy)]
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
    /// The casts have failed in this step, so `look_closely` instead.
    careful: bool,
}

/// How often a way can turn at what it meets, first as usual and then once more as often with care.
const TURNS: usize = 6;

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

/// The simple shapes of a thing that come near the box, which is seen from there.
fn each_part(at: &Pose, form: &dyn Form, near: &Aabb, look: &mut dyn FnMut(&Pose, &dyn Form)) {
    let Some(parts) = form.as_composite_shape() else { return look(at, form) };
    for part in parts.bvh().leaves(|node| node.aabb().intersects(near)) {
        parts.map_part_at(part, &mut |within, form, _| match within {
            Some(within) => look(&(at * *within), form),
            None => look(at, form),
        });
    }
}

impl Way<'_> {
    fn solid(&self, handle: ColliderHandle) -> Option<&Solid> {
        self.state.colliders.get(handle)
    }
    /// So large that a cast can be wrong about it. The parts of `Heights` are small.
    fn is_large(&self, solid: ColliderHandle) -> bool {
        self.solid(solid).is_some_and(|solid| {
            let half = solid.compute_aabb().half_extents();
            half.max_element() > 15. * self.unit && solid.shape().as_heightfield().is_none()
        })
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
        let start = self.pose;
        let stop = self.try_to_go(motion, without);
        if self.careful || !self.is_wrong(&stop, motion, without) {
            return stop;
        }
        (self.careful, self.pose) = (true, start);
        self.try_to_go(motion, without)
    }
    /// Whoever has come to something stands neither in it nor far from it, and whoever has not got close to nothing.
    fn is_wrong(&self, stop: &Option<Stop>, motion: Vector, without: Option<RigidBodyHandle>) -> bool {
        match stop {
            Some(stop) if stop.time == 0. || !self.is_large(stop.solid) => false,
            Some(stop) => {
                self.distance(stop.solid, 3. * self.gap).is_none_or(|(distance, _)| distance < -0.1 * self.gap)
            }
            // Only large things are missed.
            None => {
                let fits = |handle: ColliderHandle, solid: &Solid| {
                    self.is_large(handle)
                        && one_way(solid).is_none()
                        && (without.is_none() || solid.parent() != without)
                };
                let bounds = self.form.compute_aabb(&(self.pose * self.offset)).loosened(self.gap);
                self.ask(&fits, |ask| {
                    let mut near = ask.intersect_aabb_conservative(bounds);
                    near.any(|(solid, _)| {
                        self.distance(solid, 0.5 * self.gap).is_some_and(|(_, away)| motion.dot(away) < 0.)
                    })
                })
            }
        }
    }
    fn try_to_go(&mut self, motion: Vector, without: Option<RigidBodyHandle>) -> Option<Stop> {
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
            let found = if self.careful { self.look_closely(motion, &fits) } else { self.cast(motion, &fits) };
            let Some(stop) = found else {
                self.pose.translation += motion;
                return None;
            };
            let from_below = |up: Vector| stop.normal.dot(up) < 0.7;
            if self.solid(stop.solid).and_then(one_way).is_some_and(from_below) {
                open.push(stop.solid);
                continue;
            }
            self.pose.translation += motion * stop.time;
            let ahead = motion.normalize();
            // Rapier has no normal for some touching corners. Straight back is right enough.
            let normal = self.keep_off(stop.solid, ahead).or(stop.normal.try_normalize()).unwrap_or(-ahead);
            return Some(Stop { normal, ..stop });
        }
    }

    /// What is in the way first.
    fn cast(&self, motion: Vector, fits: &dyn Fn(ColliderHandle, &Solid) -> bool) -> Option<Stop> {
        let options = ShapeCastOptions {
            max_time_of_impact: 1.,
            target_distance: self.gap,
            stop_at_penetration: false,
            compute_impact_geometry_on_penetration: true,
        };
        let from = self.pose * self.offset;
        let (solid, hit) = self.ask(fits, |ask| ask.cast_shape(&from, motion, self.form, options))?;
        Some(Stop { time: hit.time_of_impact, solid, point: hit.witness1, normal: hit.normal1 })
    }

    /// The same, slower and more exact beside large things. It only asks how far away each one is: between two convex
    /// things that do not touch there is a plane. Whoever stays on the own side of it hits nothing, and up to it nobody
    /// has to look at anything else.
    fn look_closely(&self, motion: Vector, fits: &dyn Fn(ColliderHandle, &Solid) -> bool) -> Option<Stop> {
        let from = self.pose * self.offset;
        let reach = motion.length() + 2. * self.gap;
        let meets = |at: &Pose, form: &dyn Form| {
            let mut time = 0.;
            for turn in 1.. {
                let there = Pose { translation: from.translation + motion * time, ..from };
                // Without one it is farther away than all that is left of the way.
                let near = self.nearest(at, form, &there, reach)?;
                let into = -motion.dot(near.normal);
                if into <= 0. || near.distance - into * (1. - time) > 0.75 * self.gap {
                    break;
                }
                let free = near.distance - self.gap;
                if free <= 0.02 * self.gap || turn == 20 {
                    return Some((time, near));
                }
                time = (time + free / into).min(1.);
            }
            None
        };
        self.ask(fits, |ask| {
            let mut first: Option<Stop> = None;
            let bounds = self.form.compute_aabb(&from).loosened(reach);
            for (solid, thing) in ask.intersect_aabb_conservative(bounds) {
                let bounds = self.form.compute_aabb(&thing.position().inv_mul(&from)).loosened(reach);
                each_part(thing.position(), thing.shape(), &bounds, &mut |at, form| {
                    if let Some((time, Near { point, normal, .. })) = meets(at, form)
                        && first.as_ref().is_none_or(|first| time < first.time)
                    {
                        first = Some(Stop { time, solid, point, normal });
                    }
                });
            }
            first
        })
    }

    /// How far it is from a simple shape, if not farther than this. Of a large box it only looks at the part around it,
    /// because Rapier is wrong by centimetres beside one of a kilometre.
    fn nearest(&self, at: &Pose, form: &dyn Form, from: &Pose, within: f32) -> Option<Near> {
        let dispatcher = self.state.narrow.query_dispatcher();
        let contact = |at: &Pose, form: &dyn Form| {
            let contact = dispatcher.contact(&at.inv_mul(from), form, self.form, within).ok()??;
            let normal = at.rotation * contact.normal1;
            Some(Near { distance: contact.dist, point: *at * contact.point1, normal })
        };
        let Some(cuboid) = form.as_cuboid() else { return contact(at, form) };
        let room = 2. * (self.form.compute_local_bounding_sphere().radius + within);
        let (middle, half) = (at.inverse_transform_point(from.translation), cuboid.half_extents);
        let part = |way: f32| (middle + Vector::splat(way * room)).max(-half).min(half);
        let (low, high) = (part(-1.), part(1.));
        let part = Cuboid::new((high - low) / 2.);
        (part.half_extents.min_element() > 0.).then(|| {
            let at = Pose { translation: *at * ((low + high) / 2.), ..*at };
            contact(&at, &part)
        })?
    }
    /// How far it is from something, and in which direction that is away from it.
    fn distance(&self, solid: ColliderHandle, within: f32) -> Option<(f32, Vector)> {
        let (solid, from) = (self.solid(solid)?, self.pose * self.offset);
        let bounds = self.form.compute_aabb(&solid.position().inv_mul(&from)).loosened(within);
        let mut found: Option<(f32, Vector)> = None;
        each_part(solid.position(), solid.shape(), &bounds, &mut |at, form| {
            if let Some(near) = self.nearest(at, form, &from, within)
                && found.is_none_or(|(distance, _)| near.distance < distance)
            {
                found = Some((near.distance, near.normal));
            }
        });
        found
    }

    /// A cast stops a little too near or too far. The next one along the same face would then be
    /// stuck at its start, so keep a bit more than the gap. The direction away from it is also
    /// more exact than the one of the cast.
    fn keep_off(&mut self, solid: ColliderHandle, ahead: Vector) -> Option<Vector> {
        let wanted = 1.02 * self.gap;
        let (distance, away) = if self.careful {
            self.distance(solid, wanted)?
        } else {
            let solid = self.solid(solid)?;
            let relative = solid.position().inv_mul(&(self.pose * self.offset));
            let dispatcher = self.state.narrow.query_dispatcher();
            let contact = dispatcher.contact(&relative, solid.shape(), self.form, wanted).ok()??;
            (contact.dist, solid.position().rotation * contact.normal1)
        };
        let away = away.try_normalize()?;
        // Back where it came from, so that nobody creeps down a slope while standing.
        let against = -ahead.dot(away);
        let back = if against > 0.1 { -ahead / against } else { away };
        self.pose.translation += back * (wanted - distance).clamp(0., self.gap);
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
                let depth = touching.filter_map(|(handle, solid)| {
                    let relative = solid.position().inv_mul(&seen);
                    let contact = dispatcher.contact(&relative, solid.shape(), self.form, 0.).ok()??;
                    let away = solid.position().rotation * contact.normal1;
                    let is_in = contact.dist < -1e-4 * self.unit && self.distance(handle, 0.).is_some();
                    is_in.then_some((contact.dist, away))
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

    /// Past the edge of something above its head: a little aside and then up as it wanted to, from where it started. It
    /// does not slip against its own way. Without success it stays where it is.
    fn slip(&mut self, start: Pose, rise: Vector, level: Vector, most: f32) -> bool {
        const TRIES: u8 = 12;
        let stay = self.pose;
        // In the plane there are two sides. Those of a head that goes straight up are tried in this order.
        let ahead = level.try_normalize().filter(|_| level.length() > 0.05 * self.unit);
        let side = ahead.unwrap_or(inward(Point::RIGHT));
        for part in 1..=TRIES {
            let far = most * f32::from(part) / f32::from(TRIES);
            for side in [side, -side].into_iter().take(if ahead.is_some() { 1 } else { 2 }) {
                self.pose = start;
                if self.go(side * far, None).is_none() && self.go(rise + self.up * self.gap, None).is_none() {
                    self.pose.translation -= self.up * self.gap;
                    return true;
                }
            }
        }
        self.pose = stay;
        false
    }

    /// Over a step of at most this height: up, on and down again. Without success it stays where it is.
    fn climb(&mut self, left: Vector, height: f32) -> Option<Vector> {
        let (start, feet, length) = (self.pose, self.feet(), left.length());
        let ahead = left - self.up * left.dot(self.up);
        let ahead = ahead.normalize_or_zero() * length.max(2. * self.gap);
        self.go(self.up * height, None);
        let raised = (self.pose.translation - start.translation).dot(self.up);
        let before = self.pose.translation;
        self.go(ahead, None);
        let gone = (self.pose.translation - before).length();
        let down = if gone > self.gap / 2. { self.go(-self.up * (raised + self.gap), None) } else { None };
        let higher = (self.pose.translation - start.translation).dot(self.up) > self.gap / 10.;
        let usual = std::mem::replace(&mut self.step_height, height);
        let stands = higher && down.is_some_and(|stop| self.stands(&stop, feet));
        self.step_height = usual;
        if stands {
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
        let above = from_above(character);
        let up = finite(character.up).try_normalize().unwrap_or(inward(UP));
        // Without an up all that follows is about its sides, and so the same in every direction.
        let up = if above { Vector::ZERO } else { up };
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
            careful: false,
        };
        let mut blows = Vec::new();
        let flies = character.gravity_scale == 0. || above;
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
        let fall = character.gravity.filter(|pull| pull.is_finite() && !flies);
        let fall = fall.unwrap_or_else(|| inward(self.gravity).length() * character.gravity_scale);
        let [corner, reach] = help(character).map(|way| way.max(0.));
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
        let mut met = None;
        for turn in 0..2 * TURNS {
            if turn == TURNS {
                // Whatever has kept it from going on is not really in the way.
                let is_held = left.length() > 0.5 * dt * level.length();
                let gone = way.pose.translation.distance(before);
                if !is_held || gone > 0.01 * left.length() && !met.is_some_and(|solid| way.is_large(solid)) {
                    break;
                }
                way.careful = true;
            }
            let feet = way.feet();
            let Some(stop) = way.go(left, None) else { break };
            met = Some(stop.solid);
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
            // An edge that it has only just missed counts like a step.
            let height = match leaves {
                false => way.step_height,
                true if rise <= 0. && !above => corner,
                true => 0.,
            };
            if (!leaves || height > 0.)
                && stop.point.dot(up) - feet <= height + way.gap
                && let Some(rest) = way.climb(left, height)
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
        let (mut stop, mut steep) = (None, None);
        let feet = way.feet();
        if !leaves {
            let gone = way.pose.translation - before;
            let gone = (gone - up * gone.dot(up)).length();
            let (sin, cos) = real::sincosf(slope.to_radians());
            let down = character.snap.max(0.).max(gone * sin / cos) + 2. * way.gap;
            let start = way.pose;
            let mut found = way.go(-up * down, None);
            if !way.careful {
                let is_missed = match &found {
                    // Nobody comes down onto a wall.
                    Some(stop) => stop.normal.dot(up).abs() < 0.01 && way.is_large(stop.solid),
                    // What it stands on is below, if it is so near.
                    None => {
                        let near = |ground| Way { pose: start, ..way }.distance(ground, 2. * way.gap);
                        walker.ground.and_then(near).is_some_and(|(_, away)| away.dot(up) >= way.flat)
                    }
                };
                if is_missed {
                    (way.careful, way.pose) = (true, start);
                    found = way.go(-up * down, None);
                }
            }
            stop = found.filter(|stop| way.stands(stop, feet));
            if stop.is_none() {
                way.pose = start;
            }
        } else {
            let mut left = up * (rise * dt - if flies { 0. } else { fall * dt * dt / 2. });
            rise -= if flies { 0. } else { fall * dt };
            let whole = left.length();
            let mut met = None;
            for turn in 0..2 * TURNS {
                if turn == 4 {
                    if left.length() < 0.5 * whole || !met.is_some_and(|solid| way.is_large(solid)) {
                        break;
                    }
                    way.careful = true;
                }
                let start = way.pose;
                let Some(hit) = way.go(left, None) else { break };
                if corner > 0. && left.dot(up) > 0. && way.slip(start, left, level, corner) {
                    break;
                }
                met = Some(hit.solid);
                if !flies && left.dot(up) <= 0. && way.stands(&hit, way.feet()) {
                    stop = Some(hit);
                    break;
                }
                if left.dot(up) < 0. && (0.05..way.flat).contains(&hit.normal.dot(up)) {
                    steep = Some(hit.normal);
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
        slides(character, steep.filter(|_| !character.on_ground && !flies));
        if !character.on_ground && character.wall.is_none() && reach > 0. {
            let here = way.pose;
            // First where it goes or wants to go.
            let side = [wanted, level].into_iter().find_map(Vector::try_normalize).unwrap_or(inward(Point::RIGHT));
            character.wall = [side, -side].into_iter().find_map(|side| {
                way.pose = here;
                let stop = way.go(side * reach, None)?;
                (stop.normal.dot(up).abs() < 0.1).then(|| outward(stop.normal))
            });
            way.pose = here;
        }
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
