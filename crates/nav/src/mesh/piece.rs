//! What a mesh is made from.
use agentengine_core::{Aabb, Fault, Result, Vec3};
use agentengine_reflect::Reflect;

/// The area of everything that has no other.
pub(crate) const GROUND: &str = "ground";
/// The area where nobody can walk.
pub(crate) const BLOCKED: &str = "blocked";

/// A part of the level: the terrain, a wall, a door that is closed, or a box of mud. A mesh has them by name,
/// so that each can come and go while the game runs.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Piece {
    pub(crate) vertices: Vec<f32>,
    /// Three numbers of vertices for each triangle.
    pub(crate) triangles: Vec<u32>,
    pub(crate) area: String,
    pub(crate) solid: bool,
    pub(crate) two_sided: bool,
    /// Has no surface of its own, and gives its area to the ground inside of the box around it.
    pub(crate) zone: bool,
}

/// The corners of a box, as bits: 1 is right, 2 is up, 4 is back. Seen from outside against the clock.
const BOX: [[u32; 4]; 6] = [[2, 6, 7, 3], [0, 1, 5, 4], [0, 4, 6, 2], [1, 3, 7, 5], [4, 5, 7, 6], [0, 2, 3, 1]];

impl Piece {
    /// The triangles of a level. Seen from above, those of a floor go against the clock, as in glTF files.
    pub fn triangles(vertices: &[Vec3], indices: &[u32]) -> Self {
        Self {
            vertices: vertices.iter().flat_map(|v| v.to_array()).collect(),
            triangles: indices.to_vec(),
            ..Self::default()
        }
    }
    /// A solid box, for walls, crates and closed doors. One can walk on top of it, if it is wide enough.
    pub fn block(space: Aabb) -> Self {
        let mut block = Self::zone(space, "").solid();
        block.zone = false;
        block
    }
    /// Give everything inside of a box an area, such as `"mud"`: see [`NavSettings::areas`](crate::NavSettings).
    /// Nobody can walk in the area `"blocked"`.
    pub fn zone(space: Aabb, area: &str) -> Self {
        let corners: Vec<Vec3> = (0..8)
            .map(|i| space.position + space.size * Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32))
            .collect();
        let triangles: Vec<u32> = BOX.iter().flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d]).collect();
        Self { zone: true, area: area.to_owned(), ..Self::triangles(&corners, &triangles) }
    }
    /// The surface has an area of its own, such as `"road"`.
    pub fn area(mut self, area: &str) -> Self {
        self.area = area.to_owned();
        self
    }
    /// It is filled, so that nobody walks inside. Only right for a convex shape, which may be open at the bottom.
    pub fn solid(mut self) -> Self {
        self.solid = true;
        self
    }
    /// One can walk on both sides of a triangle. For meshes whose triangles go around in the wrong direction.
    pub fn two_sided(mut self) -> Self {
        self.two_sided = true;
        self
    }

    pub fn triangle_count(&self) -> usize {
        self.triangles.len() / 3
    }
    pub(crate) fn vertex(&self, index: u32) -> Vec3 {
        let at = index as usize * 3;
        Vec3::new(self.vertices[at], self.vertices[at + 1], self.vertices[at + 2])
    }
    pub(crate) fn each_triangle(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.triangles.chunks_exact(3).map(|t| [self.vertex(t[0]), self.vertex(t[1]), self.vertex(t[2])])
    }
    /// The lowest and the highest corner of the box around it. `None` if it is empty.
    pub(crate) fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let grow = |bounds: Option<(Vec3, Vec3)>, index: &u32| {
            let at = self.vertex(*index);
            Some(bounds.map_or((at, at), |(low, high)| (low.min(at), high.max(at))))
        };
        self.triangles.iter().fold(None, grow)
    }
    pub(crate) fn check(&self, name: &str) -> Result<()> {
        let problem = |cause: String, fix: &str| Err(Fault::new(format!("piece `{name}`: {cause}")).fix(fix));
        let count = self.vertices.len() / 3;
        if !self.vertices.len().is_multiple_of(3) || !self.triangles.len().is_multiple_of(3) {
            let cause = format!("{} indices are not a whole number of triangles", self.triangles.len());
            return problem(cause, "give three indices for each triangle");
        }
        if let Some(index) = self.triangles.iter().find(|index| **index as usize >= count) {
            return problem(format!("index {index} with only {count} vertices"), "indices start at 0");
        }
        if let Some(at) = self.vertices.iter().position(|n| !n.is_finite()) {
            return problem(format!("vertex {} is not finite", at / 3), "look for a division by zero before it");
        }
        Ok(())
    }
}
