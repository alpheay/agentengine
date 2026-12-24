//! Keep a terrain tile visible while its successor is welded on a worker.
//! Process whole tiles, so no partially uploaded geometry can be referenced.
use super::super::batch::asleep;
use super::{Arc, Fault, Gpu, HashMap, Pages, Part, Result, Weak, load, upload_part};
use crate::{Content, Mesh, NodeId, Scene};
use agentengine_core::jobs;
use std::sync::mpsc::TryRecvError;

const BUDGET: usize = 2 * 1024 * 1024;
const ASYNC: usize = 64 * 1024;
const QUEUED: usize = 16;
const TAKEOVERS: usize = 8;
/// How many lists may be made before a mesh that none of them asked for loses its place. Other
/// views ask in turns.
const PATIENCE: u64 = 30;

pub(super) struct Pending {
    // Hold the allocation whose address is the cache key.
    mesh: Mesh,
    result: jobs::Pending<Result<Vec<Arc<Part>>>>,
    /// The last list that asked for it.
    asked: u64,
}
#[derive(Default)]
pub(in crate::renderer) struct Stream {
    /// Play has begun, so meshes come one after the other.
    pub sealed: bool,
    /// The nodes whose mesh is not ready, with what they draw meanwhile.
    pub deferred: HashMap<NodeId, Option<Mesh>>,
    /// How many meshes are not ready, also those of nodes that sleep.
    pub waiting: usize,
    /// The meshes that are ready for nodes that sleep.
    pub kept: Vec<(Mesh, Arc<Part>)>,
    // Claim new buffers until World::new takes ownership.
    pub hold: Vec<Arc<Part>>,
}
fn bytes(mesh: &Mesh) -> usize {
    mesh.surfaces()
        .iter()
        .map(|s| {
            let n = s.positions.len();
            let base = if s.indices.is_empty() { n } else { s.indices.len() };
            40 * n + 8 * (base + s.lods.iter().map(|l| l.indices.len()).sum::<usize>())
        })
        .sum()
}

type Surfaces = Vec<(Mesh, Vec<Arc<Part>>)>;
/// Hold all newly uploaded surfaces until the first complete draw replaces
/// the previous picture. Dropping this ticket cancels an obsolete picture.
pub struct Warmup {
    job: Option<jobs::Pending<Result<Surfaces>>>,
    held: Surfaces,
}
impl Warmup {
    pub(in crate::renderer) fn ready(&mut self, gpu: &Gpu, pages: &mut Pages) -> Result<bool> {
        let Some(job) = &self.job else { return Ok(true) };
        self.held = match job.try_collect() {
            Ok(done) => done.map_err(|e| gpu.failure(e))?,
            Err(TryRecvError::Empty) => return Ok(false),
            Err(TryRecvError::Disconnected) => return Err(gpu.failure(Fault::new("View mesh worker stopped"))),
        };
        self.job = None;
        for (mesh, parts) in &self.held {
            for (i, part) in parts.iter().enumerate() {
                pages.surfaces.insert((mesh.key(), i, true), Arc::downgrade(part));
            }
        }
        Ok(true)
    }
}

impl Pages {
    pub(in crate::renderer) fn warm(&self, gpu: &Gpu, scene: &Scene, layers: u32) -> Warmup {
        let mut seen = std::collections::HashSet::new();
        let mut cold = Vec::new();
        let mut consider = |mesh: &Mesh| {
            // A figure only needs a place next to the others.
            if mesh.bent().is_some() {
                return;
            }
            if seen.insert(mesh.key()) && (0..mesh.surfaces().len()).any(|i| self.ready(mesh, i).is_none()) {
                cold.push(mesh.clone());
            }
        };
        scene.visit(layers, |_, node, _| {
            if asleep(node) {
                return;
            }
            match &node.content {
                Content::Mesh(m) => consider(m),
                Content::MultiMesh(m) => consider(&m.mesh),
                Content::Assembly(a) => {
                    for p in a.slots().iter().flatten() {
                        consider(&p.mesh)
                    }
                }
                _ => (),
            }
        });
        let job = (!cold.is_empty()).then(|| {
            let device = gpu.device.clone();
            jobs::Pending::spawn(move || {
                jobs::map(&cold, |mesh| {
                    let parts =
                        mesh.surfaces().iter().map(|s| upload_part(&device, load(s, true)?)).collect::<Result<_>>()?;
                    Ok((mesh.clone(), parts))
                })
                .into_iter()
                .collect()
            })
        });
        Warmup { job, held: Vec::new() }
    }

    pub(in crate::renderer) fn stream(
        &mut self,
        gpu: &Gpu,
        scene: &Scene,
        layers: u32,
        // The newest first.
        previous: &[&super::Batch],
    ) -> Result<Stream> {
        let mut out = Stream { sealed: true, ..Default::default() };
        self.lists += 1;
        let (mut fresh, mut sleeping) = (Vec::new(), Vec::new());
        let mut consider = |id, m: &Mesh, sleeps| {
            if m.bent().is_some() {
                return;
            }
            let ready = self.ready(m, 0).is_some();
            if ready && sleeps {
                out.kept.extend((0..m.surfaces().len()).filter_map(|i| self.ready(m, i).map(|part| (m.clone(), part))));
            } else if sleeps {
                sleeping.push(m.clone());
            } else if !ready {
                fresh.push((id, m.clone()));
            }
        };
        scene.visit(layers, |id, node, _| match &node.content {
            Content::Mesh(m) => consider(id, m, asleep(node)),
            Content::MultiMesh(m) if asleep(node) => consider(id, &m.mesh, true),
            _ => (),
        });
        scene.standby_meshes(|id, m| consider(id, m, true));
        self.pending.retain(|_, job| job.mesh.shared());
        let mut budget = BUDGET;
        let mut ready = HashMap::new();
        let mut taken = 0;
        for (id, m) in fresh {
            let key = m.key();
            let resident = if let Some(&yes) = ready.get(&key) {
                yes
            } else {
                let size = bytes(&m);
                // One oversized tile can use a view's entire allowance.
                let fit = budget == BUDGET || size <= budget;
                let yes = if size < ASYNC {
                    fit
                } else {
                    let ready = self.prepare_tile(gpu, &m, fit && taken < TAKEOVERS, &mut out)?;
                    taken += usize::from(ready);
                    ready
                };
                if yes {
                    budget = budget.saturating_sub(size)
                }
                ready.insert(key, yes);
                yes
            };
            if !resident {
                let old = previous.iter().find_map(|b| {
                    b.instances.iter().find(|o| o.id == id && o.multimesh.is_none()).map(|o| b.meshes[o.mesh].clone())
                });
                out.deferred.insert(id, old);
            }
        }
        // Nobody sees these yet, so even a small one is not worth a wait in this frame.
        // Never spend a frame adopting the entire queue of warmed tiles.
        for m in sleeping {
            let std::collections::hash_map::Entry::Vacant(entry) = ready.entry(m.key()) else { continue };
            let size = bytes(&m);
            let fit = taken < TAKEOVERS && (budget == BUDGET || size <= budget);
            let yes = self.prepare_tile(gpu, &m, fit, &mut out)?;
            taken += usize::from(yes);
            entry.insert(yes);
            if yes {
                budget = budget.saturating_sub(size);
                out.kept
                    .extend((0..m.surfaces().len()).filter_map(|i| self.ready(&m, i).map(|part| (m.clone(), part))));
            }
        }
        out.waiting = ready.values().filter(|yes| !**yes).count();
        Ok(out)
    }

    /// A surface that is on the card.
    pub(in crate::renderer) fn ready(&self, m: &Mesh, i: usize) -> Option<Arc<Part>> {
        [false, true].iter().find_map(|&sorted| self.surfaces.get(&(m.key(), i, sorted)).and_then(Weak::upgrade))
    }

    fn prepare_tile(&mut self, gpu: &Gpu, m: &Mesh, fit: bool, stream: &mut Stream) -> Result<bool> {
        let key = m.key();
        if let Some(job) = self.pending.get_mut(&key) {
            job.asked = self.lists;
            if !fit {
                return Ok(false);
            }
            let surfaces = match job.result.try_collect() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return Ok(false),
                Err(TryRecvError::Disconnected) => Err(Fault::new("Mesh worker stopped")),
            };
            self.pending.remove(&key);
            for (i, page) in surfaces?.into_iter().enumerate() {
                self.surfaces.insert((key, i, true), Arc::downgrade(&page));
                stream.hold.push(page);
            }
            return Ok(true);
        }
        if self.pending.len() >= QUEUED {
            // A cache can hold a mesh long after its last node has gone.
            let now = self.lists;
            self.pending.retain(|_, job| now - job.asked < PATIENCE);
        }
        if self.pending.len() < QUEUED {
            let mesh = m.clone();
            let device = gpu.device.clone();
            let result = jobs::Pending::spawn(move || {
                // A streamed mesh may be used with a blended override later.
                mesh.surfaces().iter().map(|s| upload_part(&device, load(s, true)?)).collect()
            });
            self.pending.insert(key, Pending { mesh: m.clone(), result, asked: self.lists });
        }
        Ok(false)
    }
}
