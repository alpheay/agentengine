//! The component for light that goes from wall to wall, and what of a scene throws it.
use crate::places::Places;
use crate::view::Eye;
use agentengine_canvas::Canvas;
use agentengine_core::{Color, Fault, Vec2, Vec3};
use agentengine_reflect::{Component, Reflect};
use agentengine_render::{
    self as render, Content, Instance, MultiMesh, Node, NodeId, ProbeGrid, ProbeReport, ProbeStore, Scene, Shadow,
};
use agentengine_world::{Entity, World};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(test)]
mod tests;

/// Light that goes from wall to wall, in a box around this entity. It takes the place of the light from everywhere:
/// without it a cellar is as bright as a field, with it a red wall colors the white one beside it, and a room without a
/// lamp is dark until somebody opens it. It is worked out when the scene is first drawn and then kept, so it costs little
/// in each picture. `describe probes` has an example, and what to do when something is too dark.
///
/// All that stands still throws light: meshes, terrain, lamps, the sun and the sky. Figures, moving bodies and whatever
/// has [`Movable`] only take it.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Probes {
    /// The box in metres, along the axes of the world. It does not turn with the entity. Let it end in the outer walls.
    pub size: Vec3,
    /// Metres between two points of the grid. Every room and corridor needs one at least, better three. Half of it is
    /// eight times the work.
    #[reflect(min = 0.1)]
    pub spacing: f32,
}
impl Default for Probes {
    fn default() -> Self {
        Self { size: Vec3::new(16., 6., 16.), spacing: 1.5 }
    }
}

/// The code moves it, changes its look or takes it away and brings it back. Then the light of [`Probes`] goes through it
/// and through all that is attached to it, and a [`Decal`](crate::land::Decal) on the ground is not drawn on it. A body
/// that moves, a `character` and whoever has an `animator` need no such mark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, Component)]
pub struct Movable;

/// The layer of the nodes that no picture shows: what stands still, once more, only for the probes. There nothing fades
/// before the camera or flashes after a hit, and land is as fine far away as it is near. So their light depends on the
/// state alone.
pub const LAYER: u32 = 1 << 31;

/// The boxes of a world as the renderer takes them. None without any.
pub fn wanted(world: &World, places: &Places, weight: f64, faults: &mut Vec<Fault>) -> Option<Arc<render::Probes>> {
    // Below the open sky it is as light as without probes: see `soft_surface` in `include/soft.wgsl`.
    let mut all = render::Probes { grids: Vec::new(), layers: LAYER, above: 1.14, below: 0.3 };
    for (entity, own) in world.all::<Probes>() {
        let center = places.global(world, entity, weight).origin;
        all.grids.push(ProbeGrid { center, size: own.size, spacing: own.spacing });
        if let Err(fault) = all.check() {
            all.grids.pop();
            let cause = format!("`{}` has no light of its own: {}", world.label(entity), fault.cause);
            faults.push(Fault { cause, ..fault });
        }
    }
    (!all.grids.is_empty()).then(|| Arc::new(all))
}

/// Copies of one mesh in one material.
struct Group {
    mesh: render::Mesh,
    material: render::Material,
    shadow: bool,
    node: Option<NodeId>,
    now: Vec<Instance>,
    owners: Vec<Entity>,
}

/// The nodes in [`LAYER`].
#[derive(Default)]
pub struct Still {
    groups: Vec<Group>,
    /// Which of them has the copies of a group of the stage. Several can share one.
    known: HashMap<usize, usize>,
    /// Somebody who has changed in each of the last pictures, and in how many.
    restless: Option<(Entity, u32)>,
}
/// So many pictures one after the other with something new are no accident.
const OFTEN: u32 = 4;

impl Still {
    /// `of` is the group of the stage, and what all copies there share.
    pub fn add(
        &mut self,
        owner: Entity,
        (of, mesh, material, shadow): (usize, &render::Mesh, &render::Material, bool),
        copy: Instance,
    ) {
        let is_same = |one: &Group| one.shadow == shadow && one.mesh.same(mesh) && one.material.same(material);
        let known = self.known.get(&of).copied().filter(|at| self.groups.get(*at).is_some_and(is_same));
        let at = known.or_else(|| self.groups.iter().position(is_same)).unwrap_or_else(|| {
            let (mesh, material) = (mesh.clone(), material.clone());
            self.groups.push(Group { mesh, material, shadow, node: None, now: Vec::new(), owners: Vec::new() });
            self.groups.len() - 1
        });
        self.known.insert(of, at);
        self.groups[at].now.push(copy);
        self.groups[at].owners.push(owner);
    }
    /// Take over what was added since the last time. That is somebody who has changed in its place.
    pub fn commit(&mut self, scene: &mut Scene) -> Option<Entity> {
        let mut changed = None;
        self.groups.retain_mut(|group| {
            let (now, owners) = (std::mem::take(&mut group.now), std::mem::take(&mut group.owners));
            if now.is_empty() {
                group.node.take().map(|node| scene.remove(node));
                return false;
            }
            let Some(node) = group.node else {
                let shadow = if group.shadow { Shadow::On } else { Shadow::Off };
                let content = Node::from(MultiMesh::new(group.mesh.clone(), now)).material(group.material.clone());
                group.node = Some(scene.add(Node { layers: LAYER, shadow, upright_normals: true, ..content }));
                return true;
            };
            if let Content::MultiMesh(old) = &scene[node].content
                && old.instances != now
            {
                // One that came or went moves all others up. Only a change in place tells who it was.
                if old.instances.len() == now.len() {
                    let other = old.instances.iter().zip(&now).position(|(old, now)| old != now);
                    changed = changed.or(other.map(|i| owners[i]));
                }
                if let Content::MultiMesh(old) = &mut scene[node].content {
                    old.instances = now;
                }
            }
            true
        });
        changed
    }
    /// The fault names somebody who has changed in many pictures one after the other.
    pub fn watch(&mut self, world: &World, changed: Option<Entity>) -> Option<Fault> {
        self.restless = changed.map(|who| match self.restless {
            Some((known, times)) if known == who => (who, times + 1),
            _ => (who, 1),
        });
        let (who, _) = self.restless.filter(|(_, times)| *times >= OFTEN)?;
        let who = world.label(who);
        let cause =
            format!("`{who}` changes in every picture, and each time the light of the probes is worked out again");
        Some(
            Fault::new(cause)
                .fix(format!("give `{who}` the component `movable = {{}}`: then the probes do without it")),
        )
    }
    pub fn clear(&mut self, scene: &mut Scene) {
        for node in self.groups.drain(..).filter_map(|group| group.node) {
            scene.remove(node);
        }
        *self = Self::default();
    }
    /// The scene is a new one.
    pub fn forget_nodes(&mut self) {
        self.groups.iter_mut().for_each(|group| group.node = None);
    }
}

/// How they were made, in a line.
pub fn told(report: &ProbeReport) -> String {
    let within = report.probes.iter().filter(|one| one.light.is_none()).count();
    let mut line = format!("{} probes with the light of {} lamps and suns", report.probes.len(), report.lamps);
    match report.seconds {
        Some(seconds) => line += &format!(", worked out in {seconds:.2} s"),
        None => line += ", from a file of `.x/probes`",
    }
    if within > 0 {
        line += &format!(". {within} lie within something solid and count for nothing");
    }
    line
}

/// Draw every probe in its own light. Red ones lie within something.
pub fn show(report: &ProbeReport, eye: &Eye, size: [u32; 2], canvas: &mut Canvas) {
    let pixels = Vec2::new(size[0] as f32, size[1] as f32);
    let up = eye.place.basis.orthonormalized() * Vec3::UP;
    let mut all: Vec<_> = report.probes.iter().map(|one| (-eye.local(one.at).z(), one)).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, one) in all {
        let (Some(at), Some(top)) = (eye.project(one.at, pixels), eye.project(one.at + up * 0.08, pixels)) else {
            continue;
        };
        let wide = ((top - at).length() as f32).clamp(1.5, 24.);
        let (color, wide) = match one.light {
            Some(light) => {
                let [r, g, b] = light.to_array().map(|v| f64::from(v.min(1.)));
                (Color::rgb(r, g, b).linear_to_srgb(), wide)
            }
            None => (Color::rgb(0.9, 0.1, 0.1), wide * 0.5),
        };
        canvas.draw_circle(at, wide + 1., Color::rgb(0.5, 0.5, 0.5), true, -1., true);
        canvas.draw_circle(at, wide, color, true, -1., true);
    }
}

/// Their light in files, so that the next start has it at once.
pub struct Kept {
    folder: Option<PathBuf>,
}
impl Kept {
    /// Of a game in this folder. The program for players has them beside its pack.
    pub fn new(root: &Path) -> Self {
        let is_packaged = cfg!(feature = "packaged");
        Self { folder: if is_packaged { crate::args::beside().map(|own| own.join(FOLDER)) } else { Some(below(root)) } }
    }
    fn file(&self, name: &str) -> Option<PathBuf> {
        Some(self.folder.as_ref()?.join(format!("{name}.bake")))
    }
}
/// The folder of a developer, and what it is called in the program for players.
pub fn below(root: &Path) -> PathBuf {
    root.join(".x").join(FOLDER)
}
pub const FOLDER: &str = "probes";
/// So many files are kept, those that were used last.
const FILES: usize = 24;

impl ProbeStore for Kept {
    fn load(&self, name: &str) -> Option<Vec<u8>> {
        let path = self.file(name)?;
        let bytes = std::fs::read(&path).ok()?;
        if cfg!(not(feature = "packaged")) {
            // It only decides which ones are kept.
            let file = std::fs::File::options().append(true).open(path);
            let _ = file.and_then(|file| file.set_modified(std::time::SystemTime::now()));
        }
        Some(bytes)
    }
    /// Without the file the next start only takes longer, so nobody hears of a full disk here.
    fn save(&self, name: &str, bytes: &[u8]) {
        let (Some(folder), Some(file)) = (&self.folder, self.file(name)) else { return };
        if cfg!(feature = "packaged") {
            return;
        }
        let _ = std::fs::create_dir_all(folder);
        // Another program could read it now.
        let new = file.with_extension(format!("{}.new", std::process::id()));
        if std::fs::write(&new, bytes).and_then(|()| std::fs::rename(&new, file)).is_err() {
            let _ = std::fs::remove_file(&new);
        }
        files(folder).into_iter().skip(FILES).for_each(|file| _ = std::fs::remove_file(file));
    }
}
/// The files of a folder, the last one that was used first.
pub fn files(folder: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut all: Vec<_> = all
        .filter(|file| file.extension().is_some_and(|ending| ending == "bake"))
        .map(|file| (std::cmp::Reverse(file.metadata().and_then(|data| data.modified()).ok()), file))
        .collect();
    all.sort();
    all.into_iter().map(|(_, file)| file).collect()
}
