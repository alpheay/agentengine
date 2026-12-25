//! The bones and the shapes of a model: which of them are needed, and where they go.
use crate::options::Options;
use agentengine_animation::{Local, Rig, Skeleton};
use agentengine_assets::{Model, Skin, Surface as Source};
use agentengine_core::{Basis, Fault, Quat, Result, Transform3D, Vec3};
use std::collections::{BTreeMap, BTreeSet};

pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub rest: Local,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Vertex {
    pub point: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
    pub color: [u8; 4],
    /// Which of the joints of its shape move it, and how much.
    pub joints: [(usize, f32); 4],
}

pub struct Surface {
    pub material: Option<usize>,
    pub vertices: Vec<Vertex>,
    /// Counter-clockwise, as in the file.
    pub corners: Vec<u32>,
}

/// What becomes a mesh in the file.
pub struct Shape {
    pub name: String,
    /// The bone that carries it as a whole.
    pub bone: Option<usize>,
    /// The bones that bend it, each with the way from the space of the shape into its own.
    pub joints: Vec<(usize, Transform3D)>,
    pub surfaces: Vec<Surface>,
}

/// How the whole model is moved: turned, scaled, then shifted.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub turn: Quat,
    pub scale: f32,
    pub offset: Vec3,
}

impl Place {
    pub fn matrix(&self) -> Transform3D {
        let scale = f64::from(self.scale);
        Transform3D { basis: Basis::from(self.turn) * scale, origin: self.offset }
    }

    /// A bone of the model, with or without another one above it.
    pub fn bone(&self, own: &Local, top: bool) -> Local {
        let mut own = *own;
        let way = own.position * f64::from(self.scale);
        own.position = if top { self.turn * way + self.offset } else { way };
        if top {
            own.rotation = (self.turn * own.rotation).normalized();
        }
        own
    }
}

pub struct Body {
    pub bones: Vec<Bone>,
    /// The number in the model of each bone.
    pub olds: Vec<usize>,
    pub shapes: Vec<Shape>,
    pub place: Place,
    /// Names of what was left out.
    pub lost: Vec<String>,
    /// From the lowest to the highest point, after all.
    pub size: Vec3,
}

/// A thing that is held, in the space of the bone that holds it.
pub struct Held {
    pub name: String,
    pub bone: String,
    pub shape: Shape,
}

fn node(skeleton: &Skeleton, name: &str) -> Result<usize> {
    skeleton.find(name).ok_or_else(|| Fault::new(format!("there is no node `{name}`")).fix(skeleton.advice(name)))
}

/// Bones with which an animator moves the others. A figure in a game has no use for them.
fn is_helper(name: &str) -> bool {
    let name = name.to_lowercase();
    let words = name.split(|c: char| !c.is_alphanumeric());
    let mut words = words.map(|word| word.trim_end_matches(char::is_numeric)).filter(|word| !word.is_empty());
    words.any(|word| {
        ["control", "ctrl", "ctl", "ik", "pole", "target", "mch", "org"].contains(&word) || word.ends_with("ik")
    })
}

/// `moved` says which bones the chosen clips move.
pub fn of(model: &Model, rig: &Rig, moved: &[bool], options: &Options) -> Result<(Body, Vec<Held>)> {
    let skeleton = &*rig.skeleton;
    let places = skeleton.rest.places(skeleton);
    let below = |tops: &[usize]| -> Vec<bool> {
        (0..skeleton.len()).map(|bone| tops.iter().any(|top| skeleton.is_below(bone, *top))).collect()
    };
    let mut tops = options.drop.0.iter().map(|name| node(skeleton, name)).collect::<Result<Vec<_>>>()?;
    let parts: Vec<(&String, usize)> =
        options.parts.iter().map(|(new, old)| Ok((new, node(skeleton, old)?))).collect::<Result<_>>()?;
    tops.extend(parts.iter().map(|(_, node)| node));
    let dropped = below(&tops);
    let shown: Vec<usize> =
        (0..skeleton.len()).filter(|n| model.nodes[*n].mesh.is_some_and(|_| model.nodes[*n].visible)).collect();
    let visible: Vec<usize> = shown.iter().copied().filter(|node| !dropped[*node]).collect();

    // What is needed: bones that bend something, and all others that are no helpers.
    // A body of many stiff pieces is drawn at once if they hang on the bones of a skin, and a chest with a lid is not.
    let figure = !model.skins.is_empty() || moved.iter().any(|moved| *moved);
    let bends = !model.skins.is_empty() || figure && options.merge && visible.len() > 4;
    let mut kept = vec![false; skeleton.len()];
    let mut wanted = options.keep.0.iter().map(|name| node(skeleton, name)).collect::<Result<BTreeSet<_>>>()?;
    let skin_of = |node: usize| model.skins.iter().find(|skin| skin.nodes.contains(&(node as u32)));
    let holders: Vec<Option<(usize, Transform3D)>> = parts
        .iter()
        .map(|(_, top)| {
            let nodes = shown.iter().filter(|node| skeleton.is_below(**node, *top));
            heaviest(model, nodes.filter_map(|node| Some((*node, skin_of(*node)?))), &places)
                .or_else(|| skeleton.bones[*top].parent.map(|bone| (bone, Transform3D::IDENTITY)))
        })
        .collect();
    wanted.extend(holders.iter().flatten().map(|(bone, _)| *bone).filter(|_| figure));
    for node in &visible {
        let Some(skin) = skin_of(*node) else { continue };
        for surface in surfaces(model, *node) {
            let joints = model.influences(surface).into_iter().flat_map(|(j, w)| j.into_iter().zip(w));
            wanted.extend(joints.filter(|(_, w)| *w > 0.0).map(|(j, _)| skin.joints[j as usize] as usize));
        }
    }
    for bone in (0..skeleton.len()).rev() {
        let is_shape = model.nodes[bone].mesh.is_some() && (!moved[bone] || skin_of(bone).is_some());
        let own = if figure {
            !dropped[bone] && !is_shape && !is_helper(&skeleton.bones[bone].name)
        } else {
            // A still model keeps its parts only if it should.
            !options.merge && !dropped[bone] && (model.nodes[bone].mesh.is_some() || kept[bone])
        };
        if wanted.contains(&bone) || own || skeleton.children(bone).any(|child| kept[child]) {
            kept[bone] = true;
        }
    }

    // Where everything goes.
    let turn = match options.turn {
        Some(turn) => turn,
        None => skeleton.facing().map_or(0.0, |front| {
            // To quarters of a turn, because a body is never exactly straight.
            let angle = agentengine_core::math::real::atan2f(front.x, -front.z).to_degrees();
            f64::from((angle / 90.0).round() * 90.0)
        }),
    };
    let turn = Quat::from_axis_angle(Vec3::UP, turn.to_radians());
    let shown_or_all = if visible.is_empty() { &shown } else { &visible };
    let points = shown_or_all.iter().flat_map(|node| rest_points(model, &places, *node));
    let limits = |points: &mut dyn Iterator<Item = Vec3>| {
        points.fold(None, |limits: Option<(Vec3, Vec3)>, p| {
            Some(limits.map_or((p, p), |(low, high)| (low.min(p), high.max(p))))
        })
    };
    let (low, high) = limits(&mut points.map(|p| turn * p)).unwrap_or_default();
    let mut scale = options.scale;
    if options.height > 0.0 {
        let tall = f64::from(high.y - low.y);
        if tall <= 0.0 {
            let fix = "give `scale`, the number that was printed for the character with these bones";
            return Err(Fault::new("a file without shapes has no `height`").fix(fix));
        }
        scale = options.height / tall;
    }
    let mut offset = Vec3::ZERO;
    if options.ground && f64::from(low.y).abs() * scale > 0.002 {
        offset.y = (f64::from(-low.y) * scale) as f32;
    }
    if options.center {
        let middle = (low + high) * (-0.5 * scale);
        (offset.x, offset.z) = (middle.x, middle.z);
    }
    let place = Place { turn, scale: scale as f32, offset };

    let olds: Vec<usize> = (0..skeleton.len()).filter(|bone| kept[*bone]).collect();
    let new_of = |old: usize| olds.iter().position(|bone| *bone == old);
    let bones: Vec<Bone> = olds
        .iter()
        .map(|old| {
            let parent = skeleton.bones[*old].parent;
            let mut rest = place.bone(&skeleton.rest.bones[*old], parent.is_none());
            clean(&mut rest);
            Bone { name: skeleton.bones[*old].name.clone(), parent: parent.and_then(new_of), rest }
        })
        .collect();

    let mut shapes = Shapes { model, places: &places, place, olds: &olds, bones: &bones, list: BTreeMap::new() };
    if options.shapes {
        for node in &visible {
            shapes.add(*node, bends, figure, options.merge, skeleton)?;
        }
    }
    let shapes = shapes.finish();
    let mut held = Vec::new();
    for ((name, top), holder) in parts.into_iter().zip(holders) {
        let (holder, bound) = holder.unzip();
        let into = holder.map_or(Transform3D::IDENTITY, |bone| places[bone].affine_inverse());
        // Bones have a scale of almost 1 in many files, which a thing in the hand must not get.
        let into = Transform3D { basis: Basis::from(into.basis.get_rotation_quaternion()), ..into };
        let mut shape = Shape { name: name.clone(), bone: None, joints: Vec::new(), surfaces: Vec::new() };
        for node in shown.iter().filter(|node| skeleton.is_below(**node, top)) {
            for surface in surfaces(model, *node) {
                let own = skin_of(*node).and(bound).unwrap_or(places[*node]);
                let to = Transform3D::default().scaled(Vec3::splat(place.scale)) * into * own;
                let made = read(model, surface, |_, p, n| (to * p, normal(&to, n), [(0, 0.0); 4]), flips(&to));
                push(&mut shape.surfaces, made, true);
            }
        }
        if shape.surfaces.is_empty() {
            return Err(Fault::new(format!("the part `{name}` shows nothing")).fix("name a node with a mesh"));
        }
        let bone = holder.map(|bone| skeleton.bones[bone].name.clone()).unwrap_or_default();
        held.push(Held { name: name.clone(), bone, shape });
    }
    let lost = (0..skeleton.len()).filter(|bone| !kept[*bone] && model.nodes[*bone].mesh.is_none());
    let lost = lost.map(|bone| skeleton.bones[bone].name.clone()).collect();
    let size = (high - low) * scale;
    Ok((Body { bones, olds, shapes, place, lost, size }, held))
}

/// The bone that moves most of what a skin bends, such as the head for a helmet, and the way from the space of the mesh
/// to where it is while the model rests.
fn heaviest<'a>(
    model: &Model,
    nodes: impl Iterator<Item = (usize, &'a Skin)>,
    places: &[Transform3D],
) -> Option<(usize, Transform3D)> {
    let mut sums: BTreeMap<usize, (f32, Transform3D)> = BTreeMap::new();
    for (node, skin) in nodes {
        for (joints, weights) in surfaces(model, node).iter().flat_map(|surface| model.influences(surface)) {
            for (joint, weight) in joints.into_iter().zip(weights) {
                let bone = skin.joints[joint as usize] as usize;
                let bound = places[bone] * skin.inverse_binds[joint as usize];
                sums.entry(bone).or_insert((0.0, bound)).0 += weight;
            }
        }
    }
    sums.into_iter().min_by(|a, b| b.1.0.total_cmp(&a.1.0)).map(|(bone, (_, bound))| (bone, bound))
}

/// What a tool leaves by rounding is no scale and no way.
fn clean(rest: &mut Local) {
    let near = |n: f32, to: f32, limit: f32| if (n - to).abs() < limit { to } else { n };
    let (s, p) = (rest.scale, rest.position);
    rest.scale = Vec3::new(near(s.x, 1.0, 1e-4), near(s.y, 1.0, 1e-4), near(s.z, 1.0, 1e-4));
    rest.position = Vec3::new(near(p.x, 0.0, 1e-6), near(p.y, 0.0, 1e-6), near(p.z, 0.0, 1e-6));
}

fn surfaces(model: &Model, node: usize) -> &[Source] {
    model.nodes[node].mesh.map_or(&[], |mesh| &model.meshes[mesh as usize].surfaces)
}

/// Where the vertices of a node are while the model rests.
fn rest_points(model: &Model, places: &[Transform3D], node: usize) -> Vec<Vec3> {
    let skin = model.skins.iter().find(|skin| skin.nodes.contains(&(node as u32)));
    let mut all = Vec::new();
    for surface in surfaces(model, node) {
        let points = model.points(surface);
        let influences = model.influences(surface);
        all.extend(points.into_iter().enumerate().map(|(i, p)| match skin.zip(influences.get(i)) {
            None => places[node] * p,
            Some((skin, (joints, weights))) => {
                joints.iter().zip(weights).filter(|(_, w)| **w > 0.0).fold(Vec3::ZERO, |sum, (joint, weight)| {
                    let at = skin.joints[*joint as usize] as usize;
                    sum + places[at] * (skin.inverse_binds[*joint as usize] * p) * f64::from(*weight)
                })
            }
        }));
    }
    all
}

fn normal(to: &Transform3D, n: Vec3) -> Vec3 {
    let turned = to.basis.inverse().transposed() * n;
    if turned.length() > 1e-9 { turned.normalized() } else { Vec3::UP }
}

/// Whether a matrix turns the inside out.
fn flips(to: &Transform3D) -> bool {
    to.basis.determinant() < 0.0
}

/// One surface with every vertex where `to` puts it.
fn read(
    model: &Model,
    source: &Source,
    to: impl Fn(usize, Vec3, Vec3) -> (Vec3, Vec3, [(usize, f32); 4]),
    flips: bool,
) -> Surface {
    let points = model.points(source).into_iter().zip(model.directions(source));
    let looks = model.uvs(source).into_iter().zip(model.colors(source));
    let vertices = points
        .zip(looks)
        .enumerate()
        .map(|(i, ((point, normal), (uv, color)))| {
            let (point, normal, joints) = to(i, point, normal);
            Vertex { point, normal, uv: [uv.x, uv.y], color, joints }
        })
        .collect();
    let mut corners = model.corners(source.first_index, source.indices);
    // The engine has them clockwise.
    if !flips {
        corners.as_chunks_mut::<3>().0.iter_mut().for_each(|face| face.swap(1, 2));
    }
    Surface { material: source.material.map(|m| m as usize), vertices, corners }
}

/// Join a surface to the one with the same material.
fn push(list: &mut Vec<Surface>, new: Surface, merge: bool) {
    match list.iter_mut().find(|known| merge && known.material == new.material) {
        Some(known) => {
            let first = known.vertices.len() as u32;
            known.vertices.extend(new.vertices);
            known.corners.extend(new.corners.iter().map(|corner| corner + first));
        }
        None => list.push(new),
    }
}

/// What moves together: the skin, or the bone, and the node if nothing is to be joined.
type Key = (Option<usize>, Option<usize>, Option<usize>);

struct Shapes<'a> {
    model: &'a Model,
    places: &'a [Transform3D],
    place: Place,
    olds: &'a [usize],
    bones: &'a [Bone],
    list: BTreeMap<Key, Shape>,
}

impl Shapes<'_> {
    fn new_of(&self, old: usize) -> Option<usize> {
        self.olds.iter().position(|bone| *bone == old)
    }

    /// Where a bone of the new file rests.
    fn rest(&self, new: usize) -> Transform3D {
        let own = self.bones[new].rest.matrix();
        self.bones[new].parent.map_or(own, |parent| self.rest(parent) * own)
    }

    fn add(&mut self, node: usize, bends: bool, figure: bool, merge: bool, skeleton: &Skeleton) -> Result<()> {
        let model = self.model;
        let whole = self.place.matrix();
        let name = &skeleton.bones[node].name;
        let alone = (!merge).then_some(node);
        let skins = &model.skins;
        let skin = skins.iter().position(|skin| skin.nodes.contains(&(node as u32)));
        // The nearest bone that is still there.
        let above = std::iter::successors(Some(node), |bone| skeleton.bones[*bone].parent);
        let holder = above.into_iter().find_map(|bone| self.new_of(bone));

        if let Some(index) = skin {
            let skin = &skins[index];
            // Usually the bones rest where they were when the mesh was bound to them. Then all skins are one.
            let bound: Vec<Transform3D> =
                skin.joints.iter().zip(&skin.inverse_binds).map(|(j, bind)| self.places[*j as usize] * *bind).collect();
            let first = bound.first().copied().unwrap_or_default();
            let used = surfaces(model, node).iter().flat_map(|surface| model.influences(surface));
            let used: BTreeSet<usize> = used
                .flat_map(|(joints, weights)| joints.into_iter().zip(weights))
                .filter(|(_, weight)| *weight > 0.0)
                .map(|(joint, _)| joint as usize)
                .collect();
            let base = used.first().map_or(first, |joint| bound[*joint]);
            let same = used.iter().all(|joint| alike(&bound[*joint], &base));
            let to = if same { whole * base } else { whole };
            let mut joints = BTreeMap::new();
            for joint in used {
                let bone = self.new_of(skin.joints[joint] as usize).ok_or_else(|| {
                    Fault::new(format!("`{name}` hangs on a bone that is left out")).fix("name it in `keep`")
                })?;
                let bind = if same {
                    self.rest(bone).affine_inverse()
                } else {
                    let size = Transform3D::default().scaled(Vec3::splat(self.place.scale));
                    size * skin.inverse_binds[joint] * whole.affine_inverse()
                };
                joints.insert(joint, (bone, bind));
            }
            let key = ((!same).then_some(index), None, alone);
            for surface in surfaces(model, node) {
                let influences = model.influences(surface);
                let shape = self.list.entry(key).or_insert_with(|| Shape::new(name));
                let numbers: BTreeMap<usize, usize> =
                    joints.iter().map(|(joint, (bone, bind))| (*joint, shape.joint(*bone, *bind))).collect();
                let hang = |i: usize| {
                    let (joints, weights) = influences[i];
                    std::array::from_fn(|k| match weights[k] {
                        weight if weight > 0.0 => (numbers[&(joints[k] as usize)], weight),
                        _ => (0, 0.0),
                    })
                };
                let made = read(model, surface, |i, p, n| (to * p, normal(&to, n), hang(i)), flips(&to));
                push(&mut shape.surfaces, made, merge);
            }
            return Ok(());
        }
        let at = whole * self.places[node];
        for surface in surfaces(model, node) {
            let (key, to, hang) = match holder {
                // A helmet hangs on one bone of a body that has a skin anyway.
                Some(bone) if bends => {
                    let bind = self.rest(bone).affine_inverse();
                    let shape = self.list.entry((None, None, alone)).or_insert_with(|| Shape::new(name));
                    ((None, None, alone), at, [(shape.joint(bone, bind), 1.0), (0, 0.0), (0, 0.0), (0, 0.0)])
                }
                Some(bone) if figure || !merge => {
                    ((None, Some(bone), alone), self.rest(bone).affine_inverse() * at, [(0, 0.0); 4])
                }
                _ => ((None, None, alone), at, [(0, 0.0); 4]),
            };
            let shape = self.list.entry(key).or_insert_with(|| Shape::new(name));
            shape.bone = key.1;
            push(
                &mut shape.surfaces,
                read(model, surface, |_, p, n| (to * p, normal(&to, n), hang), flips(&to)),
                merge,
            );
        }
        Ok(())
    }

    fn finish(self) -> Vec<Shape> {
        let mut shapes: Vec<Shape> = self.list.into_values().collect();
        for shape in &mut shapes {
            // A skin holds everything, also what hangs on no joint of its own.
            shape.surfaces.iter_mut().for_each(Surface::weld);
            shape.surfaces.retain(|surface| !surface.corners.is_empty());
        }
        shapes.retain(|shape| !shape.surfaces.is_empty());
        shapes
    }
}

fn alike(a: &Transform3D, b: &Transform3D) -> bool {
    let size = a.basis.rows[0].length().max(1e-9);
    let close = |a: Vec3, b: Vec3, limit: f64| (a - b).length() < limit;
    a.basis.rows.iter().zip(&b.basis.rows).all(|(a, b)| close(*a, *b, 2e-3 * size)) && close(a.origin, b.origin, 2e-3)
}

impl Shape {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_owned(), bone: None, joints: Vec::new(), surfaces: Vec::new() }
    }

    fn joint(&mut self, bone: usize, bind: Transform3D) -> usize {
        self.joints.iter().position(|(known, _)| *known == bone).unwrap_or_else(|| {
            self.joints.push((bone, bind));
            self.joints.len() - 1
        })
    }

    pub fn count(&self) -> (usize, usize) {
        let surfaces = self.surfaces.iter();
        surfaces.fold((0, 0), |(v, t), s| (v + s.vertices.len(), t + s.corners.len() / 3))
    }
}

impl Surface {
    /// Keep one of vertices that are the same, and none that no face uses.
    pub fn weld(&mut self) {
        let mut known = std::collections::HashMap::new();
        let mut vertices = Vec::new();
        for corner in &mut self.corners {
            let vertex = self.vertices[*corner as usize];
            *corner = *known.entry(vertex.code()).or_insert_with(|| {
                vertices.push(vertex);
                vertices.len() as u32 - 1
            });
        }
        self.vertices = vertices;
        let faces = self.corners.as_chunks::<3>().0.iter();
        self.corners = faces.filter(|[a, b, c]| a != b && b != c && a != c).flatten().copied().collect();
    }
}

impl Vertex {
    /// The same for two vertices that the file could not tell apart.
    fn code(&self) -> [u32; 17] {
        let short = |n: f32| ((n * 32767.0).round() as i32) as u32;
        let (p, n) = (self.point, self.normal);
        let mut code = [0; 17];
        code[..3].copy_from_slice(&[p.x, p.y, p.z].map(f32::to_bits));
        code[3..6].copy_from_slice(&[n.x, n.y, n.z].map(short));
        code[6..8].copy_from_slice(&self.uv.map(f32::to_bits));
        code[8] = u32::from_le_bytes(self.color);
        for (k, (joint, weight)) in self.joints.iter().enumerate() {
            (code[9 + k], code[13 + k]) = (*joint as u32, (weight * 255.0).round() as u32);
        }
        code
    }
}

#[test]
fn helpers_of_animators_are_known() {
    for yes in ["kneeIK.l", "control-toe-roll.l", "IK_target", "CTRL_hand", "MCH-spine", "pole.R", "handIK.001"] {
        assert!(is_helper(yes), "{yes}");
    }
    for no in ["hips", "handslot.r", "spike", "Head_end", "pelvis", "organ", "bike"] {
        assert!(!is_helper(no), "{no}");
    }
}
