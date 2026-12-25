//! What stands still, as triangles: for a mesh to walk on, or whatever else has to know the level.
use super::Physics;
use super::dim::*;
use super::physics::Outfit;
use super::posts::{Post, posts};
use agentengine_core::Vec3;
use agentengine_reflect::StateHash;
use agentengine_world::Entity;
use rapier::parry::shape::TypedShape;

/// A collider that stands still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scenery {
    pub entity: Entity,
    /// Another number when its shape or its place is another one.
    pub hash: u64,
}

/// The surface of a collider in the world. Seen from outside, the corners go against the clock.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Whether it encloses something and is convex. Ground from heights and meshes are not.
    pub solid: bool,
}

/// How many corners a round shape gets.
const ROUND: u32 = 12;

impl Physics {
    /// All colliders that stand still and stop others, in the order of their entities: those without a [`Body`],
    /// those of a fixed one, and those of any other one while it rests. Sensors and characters are left out. As of the
    /// last step, or of [`sync`](Self::sync).
    ///
    /// [`Body`]: super::Body
    pub fn scenery(&self) -> Vec<Scenery> {
        let links = self.state.links.iter().flatten();
        let still = links.filter_map(|link| {
            let outfit = link.collider.as_ref()?;
            let solid = self.state.colliders.get(outfit.handle?)?;
            let body = solid.parent().and_then(|body| self.state.bodies.get(body));
            if solid.is_sensor() || body.is_some_and(|body| !rests(body)) || self.walks(outfit) {
                return None;
            }
            let mut hash = StateHash::new();
            hash.word(outfit.shape);
            let pose = solid.position();
            let place = pose.translation.to_array().into_iter().chain(pose.rotation.to_array());
            place.chain(outfit.scale.to_array()).for_each(|number| hash.float32(number));
            Some(Scenery { entity: Entity::from_bits(link.entity), hash: hash.finish() })
        });
        still.collect()
    }

    /// The bodies that move with not more than `fastest`, and all characters, also those that stand. It is what
    /// [`scenery`](Self::scenery) leaves out: who goes somewhere has to go around it.
    pub fn moving(&self, fastest: f32) -> Vec<Post> {
        let mut all = Vec::new();
        for link in self.state.links.iter().flatten() {
            let Some(outfit) = &link.collider else { continue };
            let Some(solid) = outfit.handle.and_then(|handle| self.state.colliders.get(handle)) else { continue };
            let (Some(carrier), Some(body)) =
                (outfit.carrier, solid.parent().and_then(|body| self.state.bodies.get(body)))
            else {
                continue;
            };
            let walks = self.walks(outfit);
            let velocity = body.linvel();
            if solid.is_sensor() || (rests(body) && !walks) || velocity.length_squared() > fastest * fastest {
                continue;
            }
            posts(solid.shape(), solid.position(), &mut |middle, radius, half| {
                all.push(Post {
                    entity: Entity::from_bits(carrier),
                    at: outward(middle - Vector::Y * half),
                    radius,
                    height: 2. * half,
                    velocity: outward(velocity),
                });
            });
        }
        all
    }

    /// Whether a collider belongs to a character.
    fn walks(&self, outfit: &Outfit) -> bool {
        outfit.carrier.and_then(|carrier| self.link(Entity::from_bits(carrier))).is_some_and(|link| link.walks)
    }

    /// The surface of the collider of an entity, in the world.
    pub fn surface(&self, entity: Entity) -> Option<Surface> {
        let solid = self.state.colliders.get(self.link(entity)?.collider.as_ref()?.handle?)?;
        let mut surface = Surface { solid: true, ..Surface::default() };
        surface.add(solid.shape(), solid.position());
        Some(surface)
    }

    /// How fast the collider of an entity moves at a place in the world, in metres per second: a lift, a wheel, a
    /// crate. Zero for what stands still, and for what only trembles.
    pub fn velocity_at(&self, entity: Entity, at: Vec3) -> Vec3 {
        let solid = self.link(entity).and_then(|link| self.state.colliders.get(link.collider.as_ref()?.handle?));
        let body = solid.and_then(|solid| self.state.bodies.get(solid.parent()?));
        let velocity = body.map_or(Vector::ZERO, |body| body.velocity_at_point(inward(at)));
        if velocity.length() < 0.01 { Vec3::ZERO } else { outward(velocity) }
    }

    /// Whether [`add_model`](Self::add_model) was called with this name.
    pub fn has_model(&self, name: &str) -> bool {
        self.state.models.contains_key(name)
    }
}

/// A body that sleeps has no velocity at all.
fn rests(body: &RigidBody) -> bool {
    body.is_fixed() || (body.linvel() == Vector::ZERO && body.angvel() == AngVector::ZERO)
}

impl Surface {
    fn add(&mut self, shape: &dyn rapier::parry::shape::Shape, pose: &Pose) {
        let (points, triangles) = match shape.as_typed_shape() {
            TypedShape::Cuboid(shape) => shape.to_trimesh(),
            TypedShape::Ball(shape) => shape.to_trimesh(ROUND, ROUND / 2),
            TypedShape::Capsule(shape) => shape.to_trimesh(ROUND, ROUND / 2),
            TypedShape::Cylinder(shape) => shape.to_trimesh(ROUND),
            TypedShape::Cone(shape) => shape.to_trimesh(ROUND),
            TypedShape::ConvexPolyhedron(shape) => shape.to_trimesh(),
            TypedShape::TriMesh(shape) => {
                self.solid = false;
                (shape.vertices().to_vec(), shape.indices().to_vec())
            }
            TypedShape::HeightField(shape) => {
                self.solid = false;
                shape.to_trimesh()
            }
            TypedShape::Compound(shape) => {
                self.solid = false;
                shape.shapes().iter().for_each(|(within, part)| self.add(&**part, &(*pose * *within)));
                return;
            }
            _ => return,
        };
        let first = self.points.len() as u32;
        self.points.extend(points.into_iter().map(|point| outward(pose * point)));
        self.triangles.extend(triangles.into_iter().map(|corners| corners.map(|corner| corner + first)));
    }
}
