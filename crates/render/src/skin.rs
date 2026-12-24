//! Meshes that bend with bones, and shapes that blend into each other.
//!
//! A [`Skin`] is made once for each model. Every [`Figure`] of it has a pose of its own and gives a [`Mesh`]
//! that any node, material and shader can use. The graphics card bends the vertices before the first pass, so
//! shadows and shaders see an ordinary mesh.
//!
//! ```
//! use agentengine_core::{Result, Transform3D, Vec3};
//! use agentengine_render::{Bends, Scene, Skin, library};
//! # fn main() -> Result<()> {
//! let flag = library::plane(agentengine_core::Vec2::ONE)?;
//! let count = flag.surfaces()[0].positions.len();
//! // All of it follows the first of two joints.
//! let bends = Bends { joints: vec![[0; 4]; count], weights: vec![[1., 0., 0., 0.]; count], ..Default::default() };
//! let skin = Skin::new(flag, vec![bends], 2)?;
//!
//! let mut scene = Scene::new();
//! let figure = skin.figure();
//! scene.add(figure.mesh());
//! // Before each picture:
//! let lifted = Transform3D { origin: Vec3::UP, ..Transform3D::IDENTITY };
//! figure.pose(&[lifted, Transform3D::IDENTITY], &[])?;
//! assert_eq!(figure.bounds().position.y, 1.);
//! # Ok(())
//! # }
//! ```
use crate::Mesh;
use agentengine_core::{Aabb, Fault, Result, Transform3D, Vec3};
use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

/// How the vertices of one surface move. All lists have one entry for each vertex, or none.
#[derive(Clone, Debug, Default)]
pub struct Bends {
    /// Up to four joints that a vertex follows.
    pub joints: Vec<[u16; 4]>,
    /// How much it follows each of them. They are scaled to add up to one. A vertex without weight, and a
    /// surface without joints, follows joint 0.
    pub weights: Vec<[f32; 4]>,
    /// For each morph target how far it moves each vertex and how it changes its normal. An empty list is a
    /// target that leaves this surface alone.
    pub morphs: Vec<Vec<(Vec3, Vec3)>>,
}

/// A mesh with joints. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Skin(pub(crate) Arc<Rest>);

#[derive(Debug)]
pub(crate) struct Rest {
    pub mesh: Mesh,
    pub surfaces: Vec<Bends>,
    pub joints: usize,
    pub targets: usize,
    /// What each joint moves: the lowest and the highest corner before it is bent.
    boxes: Vec<Option<[Vec3; 2]>>,
    /// The lowest and the highest offset of each target.
    reach: Vec<[Vec3; 2]>,
}

/// More vertices than this in one surface need too many groups of a compute pass.
const MOST: usize = 64 * 65_535;

impl Skin {
    /// `mesh` is the shape without a pose. There is one entry in `surfaces` for each of its surfaces, and
    /// `joints` matrices will come with each pose.
    pub fn new(mesh: Mesh, mut surfaces: Vec<Bends>, joints: usize) -> Result<Self> {
        if surfaces.len() != mesh.surfaces().len() || mesh.bent().is_some() {
            let cause = format!("{} surfaces of a mesh with {}", surfaces.len(), mesh.surfaces().len());
            return Err(Fault::new(cause).fix("Give one `Bends` for each surface of a mesh that is no figure"));
        }
        let joints = joints.max(1);
        let targets = surfaces.iter().map(|s| s.morphs.len()).max().unwrap_or(0);
        let mut boxes: Vec<Option<[Vec3; 2]>> = vec![None; joints];
        let mut reach = vec![[Vec3::ZERO; 2]; targets];
        for (i, (own, shape)) in surfaces.iter_mut().zip(mesh.surfaces()).enumerate() {
            let count = shape.positions.len();
            let wrong = |what: &str| Err(Fault::new(format!("Surface {i} of the skin has {what}")));
            if own.joints.is_empty() && own.weights.is_empty() {
                own.joints = vec![[0; 4]; count];
                own.weights = vec![[1., 0., 0., 0.]; count];
            }
            if own.joints.len() != count || own.weights.len() != count || count > MOST {
                return wrong(&format!(
                    "{} joints and {} weights for {count} vertices",
                    own.joints.len(),
                    own.weights.len()
                ));
            }
            if own.morphs.iter().any(|m| !m.is_empty() && m.len() != count) {
                return wrong("a morph target with another number of vertices");
            }
            for (weights, joints_of) in own.weights.iter_mut().zip(&mut own.joints) {
                let sum: f32 = weights.iter().sum();
                let fine = weights.iter().all(|w| w.is_finite() && *w >= 0.);
                if !fine || weights.iter().zip(&*joints_of).any(|(w, j)| *w > 0. && usize::from(*j) >= joints) {
                    return wrong(&format!(
                        "the joints {joints_of:?} with the weights {weights:?}, but {joints} joints"
                    ));
                }
                if sum > 0. {
                    *weights = weights.map(|w| w / sum);
                } else {
                    (*weights, *joints_of) = ([1., 0., 0., 0.], [0; 4]);
                }
            }
            for ((point, weights), joints) in shape.positions.iter().zip(&own.weights).zip(&own.joints) {
                for (_, joint) in weights.iter().zip(joints).filter(|(weight, _)| **weight > 0.) {
                    let known = boxes[usize::from(*joint)].get_or_insert([*point; 2]);
                    *known = [known[0].min(*point), known[1].max(*point)];
                }
            }
            for (reach, offsets) in reach.iter_mut().zip(&own.morphs) {
                *reach = offsets.iter().fold(*reach, |[low, high], (offset, _)| [low.min(*offset), high.max(*offset)]);
            }
            own.morphs.resize(targets, Vec::new());
        }
        Ok(Self(Arc::new(Rest { mesh, surfaces, joints, targets, boxes, reach })))
    }

    /// One more figure. It stands as the mesh was made until it gets a pose.
    pub fn figure(&self) -> Figure {
        let still = vec![rows(&Transform3D::IDENTITY); self.0.joints];
        Figure(Mesh::figure(Bent { rest: self.0.clone(), now: RwLock::new(Now::new(&self.0, still, Vec::new())) }))
    }

    /// The shape without a pose.
    pub fn mesh(&self) -> &Mesh {
        &self.0.mesh
    }

    /// How each surface follows the joints, with weights that add up to one.
    pub fn surfaces(&self) -> &[Bends] {
        &self.0.surfaces
    }

    /// How many matrices a pose has.
    pub fn joints(&self) -> usize {
        self.0.joints
    }

    /// How many weights of morph targets a pose can have.
    pub fn targets(&self) -> usize {
        self.0.targets
    }
}

/// One of the figures that share a [`Skin`]. Clones have the same pose.
#[derive(Clone, Debug)]
pub struct Figure(Mesh);

impl Figure {
    /// For a node of a scene: `scene.add(figure.mesh())`. Several nodes can show it.
    pub fn mesh(&self) -> Mesh {
        self.0.clone()
    }

    /// The pose for the next picture: for each joint the matrix from the shape without a pose to where it is
    /// now, in the space of the node, and the weights of the morph targets. This needs no edit of the scene.
    pub fn pose(&self, joints: &[Transform3D], morphs: &[f32]) -> Result<()> {
        let Some(bent) = self.0.bent() else { return Ok(()) };
        if joints.len() != bent.rest.joints || morphs.len() > bent.rest.targets {
            let (own, targets) = (bent.rest.joints, bent.rest.targets);
            return Err(Fault::new(format!(
                "The pose has {} joints and {} morph weights, and the skin {own} and {targets}",
                joints.len(),
                morphs.len()
            ))
            .fix("Use the pose of the model from which the skin was made"));
        }
        let rows: Vec<Row> = joints.iter().map(rows).collect();
        if !rows.iter().flatten().flatten().chain(morphs).all(|v| v.is_finite()) {
            return Err(Fault::new("The pose has a number that is not finite"));
        }
        let active = |(i, weight): (usize, &f32)| (*weight != 0.).then_some((i as u32, *weight));
        let next = Now::new(&bent.rest, rows, morphs.iter().enumerate().filter_map(active).collect());
        *bent.now.write().unwrap_or_else(PoisonError::into_inner) = next;
        Ok(())
    }

    /// Around the figure in its pose, in the space of the node.
    pub fn bounds(&self) -> Aabb {
        self.0.bounds()
    }
}

/// Three rows of a matrix, as the shader reads them.
type Row = [[f32; 4]; 3];

fn rows(m: &Transform3D) -> Row {
    let (b, o) = (&m.basis.rows, m.origin);
    [[b[0].x, b[0].y, b[0].z, o.x], [b[1].x, b[1].y, b[1].z, o.y], [b[2].x, b[2].y, b[2].z, o.z]]
}

fn place(row: &Row, p: Vec3) -> Vec3 {
    let one = |r: &[f32; 4]| r[0] * p.x + r[1] * p.y + r[2] * p.z + r[3];
    Vec3::new(one(&row[0]), one(&row[1]), one(&row[2]))
}

/// The part of a mesh that makes it a figure.
#[derive(Debug)]
pub(crate) struct Bent {
    pub rest: Arc<Rest>,
    now: RwLock<Now>,
}

#[derive(Debug)]
pub(crate) struct Now {
    pub joints: Vec<Row>,
    /// Targets that count, with their weights.
    pub morphs: Vec<(u32, f32)>,
    pub bounds: Aabb,
    /// Another one for each pose of any figure.
    pub revision: u64,
}

impl Now {
    fn new(rest: &Rest, joints: Vec<Row>, morphs: Vec<(u32, f32)>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        // Each vertex is a mean of the places that its joints give it, so it is inside a box around them.
        let more = morphs.iter().fold([Vec3::ZERO; 2], |[low, high], (target, weight)| {
            let [a, b] = rest.reach[*target as usize].map(|way| way * f64::from(*weight));
            [low + a.min(b), high + a.max(b)]
        });
        let mut limits: Option<[Vec3; 2]> = None;
        for (row, bounds) in joints.iter().zip(&rest.boxes) {
            let Some([low, high]) = bounds else { continue };
            let (low, high) = (*low + more[0], *high + more[1]);
            let (center, half) = ((low + high) * 0.5, (high - low) * 0.5);
            let side = |r: &[f32; 4]| r[0].abs() * half.x + r[1].abs() * half.y + r[2].abs() * half.z;
            let (center, half) = (place(row, center), Vec3::new(side(&row[0]), side(&row[1]), side(&row[2])));
            let [a, b] = limits.unwrap_or([center - half, center + half]);
            limits = Some([a.min(center - half), b.max(center + half)]);
        }
        let [low, high] = limits.unwrap_or_default();
        Self { joints, morphs, bounds: Aabb::new(low, high - low), revision: NEXT.fetch_add(1, Ordering::Relaxed) }
    }
}

impl Bent {
    pub fn now(&self) -> RwLockReadGuard<'_, Now> {
        self.now.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn points(&self, surface: usize) -> Vec<Vec3> {
        let now = self.now();
        let own = &self.rest.surfaces[surface];
        let points = self.rest.mesh.surfaces()[surface].positions.iter().enumerate();
        points
            .map(|(i, point)| {
                let offsets = now
                    .morphs
                    .iter()
                    .filter_map(|(target, weight)| Some(own.morphs[*target as usize].get(i)?.0 * f64::from(*weight)));
                let point = offsets.fold(*point, |a, b| a + b);
                let parts = own.joints[i].iter().zip(&own.weights[i]).filter(|(_, weight)| **weight > 0.);
                parts.fold(Vec3::ZERO, |sum, (joint, weight)| {
                    sum + place(&now.joints[usize::from(*joint)], point) * f64::from(*weight)
                })
            })
            .collect()
    }
}

impl Mesh {
    /// The vertices of a surface where they are drawn now: bent for a [`Figure`], else those of the surface.
    /// This is for rays and tests. It works on the processor and is slow for many figures.
    pub fn points(&self, surface: usize) -> Cow<'_, [Vec3]> {
        match (self.bent(), self.surfaces().get(surface)) {
            (_, None) => Cow::Borrowed(&[]),
            (None, Some(own)) => Cow::Borrowed(&own.positions),
            (Some(bent), Some(_)) => Cow::Owned(bent.points(surface)),
        }
    }
}
