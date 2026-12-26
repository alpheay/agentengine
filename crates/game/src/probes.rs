//! The component for light that goes from wall to wall, and what of a scene throws it.
use crate::base::Base;
use crate::library::walk;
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
use std::time::SystemTime;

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

/// Whether light that goes so far from this place comes into a box.
pub fn reaches(world: &World, places: &Places, weight: f64, from: Vec3, range: f32) -> bool {
    world.all::<Probes>().any(|(entity, own)| {
        let past =
            (from - places.global(world, entity, weight).origin).abs() - (own.size + Vec3::splat(own.spacing)) * 0.5;
        past.maxf(0.).length() < f64::from(range)
    })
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
    /// Where the boxes were in the last picture.
    boxes: Vec<(Entity, Vec3)>,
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
    /// A box that is elsewhere than in the last picture.
    pub fn moved(&mut self, world: &World, places: &Places, weight: f64) -> Option<Entity> {
        let now =
            world.all::<Probes>().map(|(entity, _)| (entity, places.global(world, entity, weight).origin)).collect();
        let old = std::mem::replace(&mut self.boxes, now);
        let is_moved = |(entity, at): &&(Entity, Vec3)| old.iter().any(|(one, old)| one == entity && old != at);
        self.boxes.iter().find(is_moved).map(|(entity, _)| *entity)
    }
    /// The fault names somebody who has changed in many pictures one after the other.
    pub fn watch(&mut self, world: &World, changed: Option<Entity>) -> Option<Fault> {
        self.restless = changed.map(|who| match self.restless {
            Some((known, times)) if known == who => (who, times + 1),
            _ => (who, 1),
        });
        let (who, _) = self.restless.filter(|(_, times)| *times >= OFTEN)?;
        let (is_box, who) = (world.has::<Probes>(who), world.label(who));
        let cause =
            format!("`{who}` changes in every picture, and each time the light of the probes is worked out again");
        Some(Fault::new(cause).fix(if is_box {
            format!("take `probes` away from `{who}`, and give them to an entity that stands still")
        } else {
            format!("give `{who}` the component `movable = {{}}`: then the probes do without it")
        }))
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
    assets: PathBuf,
}
impl Kept {
    /// Of a game in this folder. The program for players has them beside its pack.
    pub fn new(root: &Path) -> Self {
        let is_packaged = cfg!(feature = "packaged");
        let folder = if is_packaged { crate::args::beside().map(|own| own.join(FOLDER)) } else { Some(below(root)) };
        Self { folder, assets: root.join("assets") }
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
/// So many files are kept, those that were used last. Each edit of a wall makes another one, and so does each door that is
/// open or shut. Of those from before the last change in `assets` only so many stay for the same boxes.
const FILES: usize = 48;
const SAME: usize = 4;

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
        let changed = changed(&self.assets);
        // A wall that is moved about for an hour does not push the other scenes out.
        let (first, more): (Vec<_>, Vec<_>) = files(folder).into_iter().partition(|(nth, ..)| *nth < SAME);
        for (at, (nth, used, file)) in first.into_iter().chain(more).enumerate() {
            if at >= FILES || nth >= SAME && used <= changed {
                let _ = std::fs::remove_file(file);
            }
        }
    }
}
/// The files of a folder, the last one that was used first, with the time of that. The number counts those of the same boxes.
fn files(folder: &Path) -> Vec<(usize, SystemTime, PathBuf)> {
    let mut all = Vec::new();
    walk(folder, 0, "bake", &mut |file, data| {
        all.push((data.modified().unwrap_or(SystemTime::UNIX_EPOCH), file.to_owned()));
    });
    all.sort_by(|a, b| b.cmp(a));
    let mut known: HashMap<String, usize> = HashMap::new();
    let numbered = all.into_iter().map(|(used, file)| {
        let count = known.entry(boxes_of(&file)).or_default();
        *count += 1;
        (*count - 1, used, file)
    });
    numbered.collect()
}
/// The [`name`](render::Probes::name) of the boxes that a file is of.
fn boxes_of(file: &Path) -> String {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    name.split_once('-').map_or(String::new(), |(boxes, _)| boxes.to_owned())
}

/// The files that players need. For the same boxes that is the one that was used last, and all that were used since a file of
/// the game has changed, as a door can be open and shut. The others are of walls that are no more.
pub fn current(root: &Path) -> Vec<PathBuf> {
    let changed = changed(&root.join("assets"));
    let all = files(&below(root)).into_iter();
    all.filter(|(nth, used, _)| *nth == 0 || *used > changed).map(|(.., file)| file).collect()
}
/// When a file of the game has changed that says how a scene looks.
fn changed(folder: &Path) -> SystemTime {
    let mut last = SystemTime::UNIX_EPOCH;
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, name) = (item.path(), item.file_name());
        let ending = path.extension().and_then(|own| own.to_str()).unwrap_or_default();
        // The icon of the program, what one hears, letters, and what a system leaves everywhere.
        let shows_nothing = name == "icon.png"
            || ["wav", "ogg", "qoa", "ttf", "otf"].contains(&ending)
            || name.to_string_lossy().starts_with('.');
        match item.metadata() {
            _ if shows_nothing => {}
            Ok(data) if data.is_dir() => last = last.max(changed(&path)),
            Ok(data) => last = last.max(data.modified().unwrap_or(last)),
            Err(_) => {}
        }
    }
    last
}
/// The scenes with probes, each with the name of its boxes. Boxes that only the code makes are not known here.
pub fn scenes(base: &Base) -> Vec<(String, String)> {
    let parts = base.scenes.included();
    let boxes = |scene: &str| {
        let mut world = World::with_types((*base.types).clone());
        // What is wrong in a scene was told before.
        let _ = base.scenes.load(&mut world, scene);
        let boxes = wanted(&world, &Places::default(), 1., &mut Vec::new())?;
        Some((scene.to_owned(), boxes.name()))
    };
    base.scenes.scenes().filter(|scene| !parts.contains(scene)).filter_map(boxes).collect()
}
/// Whether one of these files has light for boxes of this name.
pub fn has_light(boxes: &str, files: &[PathBuf]) -> bool {
    files.iter().any(|file| boxes_of(file) == boxes)
}
