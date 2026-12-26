//! The lamps of a picture with a grid, and what their shadow maps show.
use super::super::{
    batch::{self, Object},
    lamps::{
        grid::{Cone, Reach},
        maps::{Job, Maps, Shape, Wanted, fade},
    },
};
use super::*;
use crate::{LampShadow, NodeId};
use std::hash::{DefaultHasher, Hash, Hasher};

/// A wider cone has the six faces of a cube, because one map would be blurred in the middle.
const WIDE: f32 = 60.;
/// A simpler version of a mesh may be off by this many texels of a shadow map.
const ERROR: f64 = 0.5;

/// What a node looks like in a shadow map, apart from where it is and `lod_bias`: both change without a new list.
pub(super) fn key(source: &Object, mesh: &crate::Mesh, scene: &Batch, materials: &Materials) -> u64 {
    let mut h = DefaultHasher::new();
    (mesh.key(), source.cast_shadow as u8, source.generation).hash(&mut h);
    source.multimesh.as_ref().map(Arc::as_ptr).hash(&mut h);
    for m in &source.materials {
        let Some((index, bound)) = m.and_then(|m| Some((m, materials.bound[m].as_ref()?))) else { continue };
        let state = &materials.kinds[bound.kind].state;
        (state.pass == Pass::Transparent, state.cull as u8).hash(&mut h);
        if materials.shadow[bound.kind].is_some() {
            let own = &scene.materials[index];
            (own.key(), own.revision(), bound.kind, source.edited).hash(&mut h);
        }
    }
    h.finish()
}

/// Whether the shader of a material has its own shadow, which can depend on more than the mesh.
fn own_shadow(material: usize, materials: &Materials) -> bool {
    materials.bound[material].as_ref().is_some_and(|b| materials.shadow[b.kind].is_some())
}

impl Lamp {
    /// False for a lamp that a game has faded out by its range or by its cone.
    pub fn shines(&self) -> bool {
        // The shader has the cosine as `f32`, and cannot use a cone that is closed for it.
        self.range != 0. && self.cone.is_none_or(|(_, cos)| (cos as f32) < 1.)
    }
    pub(super) fn shape(&self, source: &batch::Lamp, shadow: &LampShadow) -> Result<Shape> {
        let far = source.light.range;
        let angle = source.light.spot.map(|s| s.angle);
        if !(far.is_finite() && far > 0.) || angle.is_some_and(|a| !(a > 0. && a < 180.)) {
            return Err(Fault::new("A lamp with a shadow needs a finite range and a cone of more than 0 degrees")
                .at(format!("{:?}", source.id), 0)
                .fix("Set Light::range above 0 and Spot::angle, half the opening angle, between 0 and 180"));
        }
        let near = if shadow.near > 0. { shadow.near.min(far * 0.5) } else { far / 64. };
        let cone = angle.filter(|a| *a <= WIDE).map(|a| agentengine_core::real::tan(f64::from(a).to_radians()));
        // Turning a lamp that shines everywhere changes nothing.
        let pose = if angle.is_some() { self.pose } else { Pose { origin: self.pose.origin, ..Pose::default() } };
        Ok(Shape { pose, near, far, cone })
    }
    /// Width of its light in the picture, in pixels.
    fn pixels(&self, view: &View, height: u32) -> f64 {
        let wide = self.cone.map_or(1., |(sin, cos)| if cos > sin { sin / cos } else { 1. }) * 2. * self.range;
        let focal = f64::from(height) / (2. * view.height);
        if view.parallel {
            return wide * focal;
        }
        // What it lights is closer to the camera than the lamp.
        let distance = length(sub(self.pose.origin, view.pose.origin));
        wide * focal / (distance - 0.5 * self.range).max(0.25 * self.range)
    }
}

impl World {
    /// Choose the lamps of a picture that sorts them into a grid. Those that come last fade out.
    pub fn choose_many(&mut self, gpu: &Gpu, view: &View, height: u32, scene: &Batch, limit: usize) {
        let mut next: Vec<usize> = (0..self.lamps.len()).filter(|&i| self.lamps[i].shines()).collect();
        self.strength.clear();
        if next.len() > limit {
            let planes = view.frustum(view.near, view.far).planes;
            next.retain(|&i| self.lamps[i].bounds.inside(&planes));
        }
        if next.len() > limit {
            let importance = |i: usize| scene.lamps[i].casts.map_or(1., |c| f64::from(c.importance));
            let scores: Vec<f64> =
                (0..self.lamps.len()).map(|i| self.lamps[i].pixels(view, height) * importance(i)).collect();
            next.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
            let out = scores[next[limit]];
            next.truncate(limit);
            next.sort_unstable();
            self.strength.extend(next.iter().map(|&i| fade(scores[i], out) as f32));
        } else {
            self.strength.resize(next.len(), 1.);
        }
        if self.lit != next || !self.grid {
            (self.lit, self.grid) = (next, true);
            self.draws();
            if !self.draws.is_empty() {
                gpu.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&self.draws));
            }
        }
    }
    /// Whether the light of a lamp reaches between these planes.
    pub fn in_picture(&self, lamp: usize, planes: &[Plane]) -> bool {
        self.lamps[lamp].shines() && self.lamps[lamp].bounds.inside(planes)
    }
    /// The lamps of this picture and how much of their light it has.
    pub fn lit(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.lit.iter().enumerate().map(|(i, &lamp)| (lamp, self.strength.get(i).copied().unwrap_or(1.)))
    }
    /// The space that each lamp of the picture lights, for the grid.
    pub fn reaches(&self, view: &Pose) -> Vec<Reach> {
        let v3 = |v: V3| v.map(|x| x as f32);
        let reach = |&i: &usize| {
            let l = &self.lamps[i];
            let axis = v3(view.turn(scale(l.pose.axes[2], -1.)));
            let cone = l.cone.map(|(sin, cos)| Cone { axis, sin: sin as f32, cos: cos as f32 });
            Reach { center: v3(view.apply(l.pose.origin)), range: l.range as f32, cone }
        };
        self.lit.iter().map(reach).collect()
    }
    /// The lamps of the picture that ask for a shadow, each with its number.
    pub fn wanted(&self, view: &View, height: u32, scene: &Batch) -> Result<Vec<(usize, Wanted)>> {
        let planes = view.frustum(view.near, view.far).planes;
        let mut list = vec![];
        for (index, strength) in self.lit() {
            let (lamp, source) = (&self.lamps[index], &scene.lamps[index]);
            let Some(shadow) = source.shadow() else { continue };
            let shape = lamp.shape(source, &shadow)?;
            if strength > 0. && self.in_picture(index, &planes) {
                let pixels = lamp.pixels(view, height) * f64::from(shadow.importance.max(0.));
                list.push((index, Wanted::new(source.id, shape, pixels, f64::from(shadow.softness))));
            }
        }
        Ok(list)
    }

    /// For the maps, once per picture.
    pub fn disturbed(&mut self) -> Vec<Bounds> {
        std::mem::take(&mut self.disturbed)
    }
    /// The parameters of a material have changed, which can move the vertices in its shadow.
    pub fn edited(&mut self, material: usize, scene: &Batch, materials: &Materials) {
        if own_shadow(material, materials) {
            self.disturb_all(scene, |o| o.materials.contains(&Some(material)));
        }
    }
    /// So can the data of the parts of these assemblies.
    pub fn patched(&mut self, assemblies: &[NodeId], scene: &Batch, materials: &Materials) {
        if !assemblies.is_empty() {
            let own = |o: &Object| o.materials.iter().flatten().any(|&m| own_shadow(m, materials));
            self.disturb_all(scene, |o| assemblies.contains(&o.id) && own(o));
        }
    }
    fn disturb_all(&mut self, scene: &Batch, which: impl Fn(&Object) -> bool) {
        if self.tracks {
            let hit = self.nodes.iter().zip(&scene.instances).filter(|(_, o)| which(o));
            self.disturbed.extend(hit.map(|(n, _)| n.bounds));
        }
    }
    /// Shaders that move their vertices with the time have a new shadow at any new time.
    pub fn wave(&mut self, time: f32) {
        if self.time.replace(time) != Some(time) && self.tracks {
            self.disturbed.extend(self.nodes.iter().filter(|n| n.waves && n.cast).map(|n| n.bounds));
        }
    }
    /// Which nodes are near enough to be drawn, and which of them came or went in the shadows.
    pub fn range(&mut self, eye: V3) {
        for n in &mut self.nodes {
            let limited = n.range != [0., f64::INFINITY];
            if limited {
                let distance = length(sub(n.bounds.center(), eye));
                // Enter only after crossing the inner edge. Stay visible
                // until crossing the outer edge on the way back.
                let sign = if n.in_range { -1. } else { 1. };
                n.in_range = (n.range[0] <= 0. || distance >= n.range[0] + sign * n.margins[0])
                    && distance <= n.range[1] - sign * n.margins[1];
            }
            let cast = self.tracks && n.solid && (n.in_range || !limited);
            if cast != n.cast {
                n.cast = cast;
                self.disturbed.push(n.bounds);
            }
        }
    }
    /// Take over from the last draw list what the shadow maps already show.
    pub fn inherit(&mut self, old: &mut World, scene: &Batch) {
        if !self.tracks || !old.tracks {
            return;
        }
        self.disturbed.append(&mut old.disturbed);
        self.time = old.time;
        // The surfaces of an assembly are nodes with the same id.
        fn number<'a>(last: &mut (Option<NodeId>, usize), id: &'a NodeId) -> (&'a NodeId, usize) {
            *last = (Some(*id), if last.0 == Some(*id) { last.1 + 1 } else { 0 });
            (id, last.1)
        }
        let poses: HashMap<_, _> = old
            .figures
            .iter()
            .map(|(i, revision)| (&old.nodes[*i], *revision))
            .map(|(n, revision)| ((n.id, n.key), (revision, n.bounds)))
            .collect();
        let mut last = (None, 0);
        let mut known: HashMap<_, _> = old
            .nodes
            .iter()
            .zip(&scene.instances)
            .map(|(n, o)| (number(&mut last, &n.id), (n, o)))
            .filter(|(_, (n, _))| n.cast)
            .collect();
        let mut last = (None, 0);
        for n in &mut self.nodes {
            let name = number(&mut last, &n.id);
            // Copies that changed just before the new list were never drawn from the old one.
            let same = known.get(&name).is_some_and(|(o, source)| {
                let looks = o.key == n.key && o.pose == n.pose && o.lod_bias == n.lod_bias;
                n.solid && looks && source.changed.is_empty()
            });
            if same {
                n.cast = true;
                known.remove(&name);
            }
        }
        self.disturbed.extend(known.values().map(|(n, _)| n.bounds));
        // The maps show the pose that a figure had then. `follow` compares it with the one of now.
        for (i, revision) in &mut self.figures {
            let n = &mut self.nodes[*i];
            if let Some(then) = poses.get(&(n.id, n.key)).filter(|_| n.cast) {
                (*revision, n.bounds) = *then;
            }
        }
    }

    /// Whether any lamp reaches this node.
    pub(super) fn reached(&self, node: &Node) -> bool {
        self.lit.iter().any(|&i| {
            let l = &self.lamps[i];
            l.mask & node.layers != 0 && l.bounds.touches(&node.bounds)
        })
    }
    /// The draw calls of each job.
    pub fn faces(&self, materials: &Materials, maps: &Maps, jobs: &[Job]) -> Vec<Vec<Call>> {
        let mut lists = vec![vec![]; jobs.len()];
        let mut start = 0;
        for group in jobs.chunk_by(|a, b| a.0 == b.0) {
            let map = &maps.maps[group[0].0];
            let half = map.shape.half(map.size);
            let texel = 2. * half / f64::from(map.size);
            for n in self.nodes.iter().filter(|n| n.cast) {
                let mask = map.shape.touches(&n.bounds, half);
                if group.iter().all(|(_, face)| mask >> face & 1 == 0) {
                    continue;
                }
                let error = n.bounds.distance(map.shape.pose.origin).max(map.shape.near) * texel * ERROR;
                for item in &self.items[n.items.clone()] {
                    let Some(call) = self.caster(item, n, materials, error) else { continue };
                    for (list, _) in lists[start..].iter_mut().zip(group).filter(|(_, (_, f))| mask >> f & 1 != 0) {
                        append(list, call.clone());
                    }
                }
            }
            start += group.len();
        }
        lists.iter_mut().for_each(|list| sort_shadow(list));
        lists
    }
    /// `error` is how far a simpler version may be off, in metres.
    fn caster(&self, item: &Item, node: &Node, materials: &Materials, error: f64) -> Option<Call> {
        let part = &self.parts[item.part];
        let (kind, group, row) = item.look.unwrap_or((usize::MAX, usize::MAX, None));
        let state = materials.kinds.get(kind).map(|k| &k.state);
        if state.is_some_and(|s| s.pass == Pass::Transparent) {
            return None;
        }
        let fits = part.lods.iter().take_while(|l| l.edge_length * node.scale <= error).last();
        let triangles = fits.map_or(&part.triangles, |l| &l.triangles);
        let own = materials.shadow.get(kind).is_some_and(Option::is_some);
        // The fourth list of an assembly is that of the lamps.
        let offset = if item.commands.is_empty() { 0 } else { self.compact[item.bank].commands * 3 };
        Some(Call {
            page: item.part,
            bank: item.bank,
            commands: item.commands.start + offset..item.commands.end + offset,
            kind,
            group,
            row,
            plain: false,
            indices: if own { &triangles.look } else { &triangles.shape }.clone(),
            base_vertex: part.base_vertex,
            instances: item.first_instance..item.first_instance + item.instances,
            shadow_cull: shadow_cull(node, state),
            own,
            sort: Default::default(),
        })
    }
}
