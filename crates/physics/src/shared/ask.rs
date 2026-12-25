//! Questions about what is where.
use super::dim::*;
use super::physics::Physics;
use super::shape::build;
use super::{Place, Shape};
use crate::common::Layers;
use agentengine_reflect::Wall;
use agentengine_world::Entity;
use rapier::geometry::Collider as Solid;
use rapier::parry::query::{PointProjection, PointQuery, Ray, ShapeCastOptions, ShapeCastStatus};

/// Which colliders a question is about: `Filter::on("enemy").without(player)`.
#[derive(Clone, Debug)]
pub struct Filter {
    pub layers: Layers,
    /// Entities that do not count, with all colliders of their bodies.
    pub without: Vec<Entity>,
    /// Sensors count too.
    pub sensors: bool,
    /// Only what stands still or is moved by the game: no body that falls, and no character.
    pub still: bool,
}

impl Default for Filter {
    fn default() -> Self {
        Self::all()
    }
}

impl Filter {
    /// Everything but sensors.
    pub fn all() -> Self {
        Self { layers: Layers::All, without: Vec::new(), sensors: false, still: false }
    }
    /// Only what is on these layers.
    pub fn on(layers: impl Into<Layers>) -> Self {
        Self { layers: layers.into(), ..Self::all() }
    }
    /// Leave out an entity, most often the one that asks.
    pub fn without(mut self, entity: Entity) -> Self {
        self.without.push(entity);
        self
    }
    /// Sensors count too.
    pub fn sensors(mut self) -> Self {
        self.sensors = true;
        self
    }
    /// Leave out bodies that fall and characters, for what only asks about the level: walls, floors, doors.
    pub fn still(mut self) -> Self {
        self.still = true;
        self
    }
}

/// What a ray or a shape has hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub entity: Entity,
    pub point: Point,
    /// Away from what was hit. Zero if it started inside.
    pub normal: Point,
    /// From the start, and 0 inside.
    pub distance: f32,
}

impl Hit {
    fn new(solid: &Solid, point: Vector, normal: Vector, distance: f32) -> Self {
        let entity = Entity::from_bits(solid.user_data as u64);
        Self { entity, point: outward(point), normal: outward(normal), distance }
    }
}

impl Physics {
    /// Whether this belongs to the level.
    fn stands(&self, solid: &Solid) -> bool {
        let Some(body) = solid.parent().and_then(|body| self.state.bodies.get(body)) else { return true };
        let walks = || self.link(Entity::from_bits(body.user_data as u64)).is_some_and(|link| link.walks);
        !body.is_dynamic() && !walks()
    }
    /// Ask with a filter that is ready for Rapier.
    fn asking<R>(&self, filter: &Filter, ask: impl FnOnce(QueryPipeline) -> R) -> R {
        self.asking_only(filter, |_| true, ask)
    }
    fn asking_only<R>(&self, filter: &Filter, only: fn(&Solid) -> bool, ask: impl FnOnce(QueryPipeline) -> R) -> R {
        let state = &self.state;
        let bits = state.layers.bits(&filter.layers);
        let fits = |_: ColliderHandle, solid: &Solid| {
            let body = || solid.parent().and_then(|body| state.bodies.get(body)).map(|body| body.user_data as u64);
            solid.collision_groups().memberships.bits() & bits != 0
                && only(solid)
                && !filter
                    .without
                    .iter()
                    .any(|entity| solid.user_data as u64 == entity.to_bits() || body() == Some(entity.to_bits()))
                && (!filter.still || self.stands(solid))
        };
        let mut query = QueryFilter::new().predicate(&fits);
        if !filter.sensors {
            query = query.exclude_sensors();
        }
        ask(state.broad.as_query_pipeline(state.narrow.query_dispatcher(), &state.bodies, &state.colliders, query))
    }

    /// The first thing on a line. The direction needs no length of 1. Something that the line
    /// starts in is hit at once, so leave out who asks: `Filter::all().without(player)`.
    pub fn ray(&self, from: Point, direction: Point, length: f32, filter: &Filter) -> Option<Hit> {
        let ray = Ray::new(inward(from), inward(direction).try_normalize()?);
        let from_solid = |(handle, hit): (ColliderHandle, rapier::parry::query::RayIntersection)| {
            let distance = hit.time_of_impact;
            let normal = if distance > 0. { hit.normal } else { Vector::ZERO };
            Some(Hit::new(self.state.colliders.get(handle)?, ray.point_at(distance), normal, distance))
        };
        self.asking(filter, |ask| ask.cast_ray_and_get_normal(&ray, length, true).and_then(from_solid))
    }
    /// Everything on a line, the nearest first.
    pub fn ray_all(&self, from: Point, direction: Point, length: f32, filter: &Filter) -> Vec<Hit> {
        let Some(direction) = inward(direction).try_normalize() else { return Vec::new() };
        let ray = Ray::new(inward(from), direction);
        let hit = |(_, solid, hit): (_, &Solid, rapier::parry::query::RayIntersection)| {
            let distance = hit.time_of_impact;
            let normal = if distance > 0. { hit.normal } else { Vector::ZERO };
            Hit::new(solid, ray.point_at(distance), normal, distance)
        };
        let mut all: Vec<_> = self.asking(filter, |ask| ask.intersect_ray(ray, length, true).map(hit).collect());
        all.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.entity.cmp(&b.entity)));
        all
    }

    /// What stands between two places and takes sound: scenery, doors and large bodies. Characters, sensors and what is
    /// smaller than a metre do not. What one of the places is in counts only if there is nothing else, see [`Wall`].
    pub fn wall(&self, from: Point, to: Point) -> Option<Wall> {
        let way = inward(to) - inward(from);
        let length = way.length();
        let there = Ray::new(inward(from), way.try_normalize()?);
        let back = Ray::new(inward(to), -there.dir);
        let small = 0.5 * self.unit;
        let mut around = [None; 8];
        let mut inside: Option<Wall> = None;
        for turn in 0..around.len() {
            let stands = |handle: ColliderHandle, solid: &Solid| {
                let carrier = solid.parent().and_then(|body| self.state.bodies.get(body));
                let carrier = carrier.map(|body| Entity::from_bits(body.user_data as u64));
                !around.contains(&Some(handle))
                    && !carrier.and_then(|carrier| self.link(carrier)).is_some_and(|link| link.walks)
                    && solid.shape().compute_local_bounding_sphere().radius >= small
            };
            let query = QueryFilter::new().exclude_sensors().predicate(&stands);
            let state = &self.state;
            let ask =
                state.broad.as_query_pipeline(state.narrow.query_dispatcher(), &state.bodies, &state.colliders, query);
            let Some((first, near)) = ask.cast_ray(&there, length, true) else { break };
            let Some((last, far)) = ask.cast_ray(&back, length, true) else { break };
            let handle = if near > 0. && far <= 0. { last } else { first };
            let entity = state.colliders.get(handle)?.user_data as u64;
            let wall = Wall { entity, near, far, unit: self.unit };
            if wall.parts() {
                return Some(wall);
            }
            let old = inside.unwrap_or(wall);
            inside = Some(Wall { near: old.near.min(near), far: old.far.min(far), ..old });
            around[turn] = Some(handle);
        }
        inside
    }

    /// The first thing that a shape hits on its way, for thick shots, swords and cameras. The
    /// distance is how far the shape can go.
    pub fn cast(&self, shape: &Shape, from: &Place, motion: Point, filter: &Filter) -> Option<Hit> {
        let shape = build(shape, inward(from.scale), &self.state.models).ok()?;
        let (pose, motion) = (pose_of(from), inward(motion));
        let options = ShapeCastOptions {
            max_time_of_impact: 1.,
            stop_at_penetration: true,
            compute_impact_geometry_on_penetration: true,
            ..Default::default()
        };
        self.asking(filter, |ask| {
            let (handle, hit) = ask.cast_shape(&pose, motion, &*shape, options)?;
            let solid = self.state.colliders.get(handle)?;
            // The first shape of the answer is what was hit, seen in the world.
            let inside = hit.status == ShapeCastStatus::PenetratingOrWithinTargetDist;
            let normal = if inside { Vector::ZERO } else { hit.normal1 };
            Some(Hit::new(solid, hit.witness1, normal, hit.time_of_impact * motion.length()))
        })
    }

    /// Everything that a shape is in, sorted by entity.
    pub fn overlap(&self, shape: &Shape, place: &Place, filter: &Filter) -> Vec<Entity> {
        let Ok(shape) = build(shape, inward(place.scale), &self.state.models) else { return Vec::new() };
        let mut all: Vec<_> = self.asking(filter, |ask| {
            let inside = ask.intersect_shape(pose_of(place), &*shape);
            inside.map(|(_, solid)| Entity::from_bits(solid.user_data as u64)).collect()
        });
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The nearest place on anything within reach. The normal points from there to the asked
    /// point. Inside of something it is the point itself, with a distance of 0.
    pub fn closest(&self, point: Point, reach: f32, filter: &Filter) -> Option<Hit> {
        let point = inward(point);
        let far = |best: &Option<(ColliderHandle, PointProjection)>| {
            best.map_or(reach, |(_, near)| (point - near.point).length())
        };
        let is_other = |solid: &Solid| solid.shape().as_heightfield().is_none();
        let mut best = self.asking_only(filter, is_other, |ask| ask.project_point(point, reach, true));
        // Rapier forgets the reach here: high above the ground it would go through thousands of triangles.
        self.asking_only(
            filter,
            |solid| solid.shape().as_heightfield().is_some(),
            |ask| {
                let around = Vector::splat(far(&best));
                for (handle, solid) in ask.intersect_aabb_conservative(Aabb::new(point - around, point + around)) {
                    best = near_ground(solid, point, far(&best)).map(|near| (handle, near)).or(best);
                }
            },
        );
        let (handle, near) = best?;
        let distance = if near.is_inside { 0. } else { far(&best) };
        Some(Hit::new(
            self.state.colliders.get(handle)?,
            near.point,
            (point - near.point).normalize_or_zero(),
            distance,
        ))
    }
}

/// The nearest place on ground from heights, if it is nearer than `reach`.
fn near_ground(solid: &Solid, point: Vector, reach: f32) -> Option<PointProjection> {
    let field = solid.shape().as_heightfield()?;
    let point = solid.position().inverse_transform_point(point);
    let all = field.root_aabb();
    // From here nothing of it is farther away.
    let reach = reach.min((point - all.center()).length() + all.extents().length());
    let mut look = reach.min(all.extents().length() / 256.);
    loop {
        // What is found within the box is the nearest one, because all that is nearer lies in it too.
        let near = field.project_local_point_with_max_dist(point, true, look);
        if near.is_some() || look >= reach {
            let near = near.filter(|near| (near.point - point).length() < reach)?;
            return Some(near.transform_by(solid.position()));
        }
        look = reach.min(look * 4.);
    }
}
