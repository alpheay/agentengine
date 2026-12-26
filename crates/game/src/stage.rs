//! Keeps the scene of the renderer like the world. Needs no graphics card.
use crate::dye;
use crate::figures;
use crate::library::Library;
use crate::look::{Finish, Flash, Hidden, Light, Look, Material, Mesh};
use crate::places::Places;
use crate::probes::{self, Probes, Still};
use crate::scenery::{self, Scenery};
use crate::shapes;
use crate::surface::{self, Left, Rich, Sway};
use crate::trail::Trails;
use crate::veil::{self, Fades, Line};
use crate::water::{Water, Waters};
use agentengine_animation::{Animator, Shown};
use agentengine_core::{Aabb, Basis, Color, Fault, Transform3D, Vec2, Vec3, Vec4};
use agentengine_particles::Emitter;
use agentengine_render::{
    self as render, Content, Figure, Instance, LampShadow, MultiMesh, Node, NodeId, Scene, Shadow, Skin as Suit, Spot,
    Surface, Texture, models, params,
};
use agentengine_world::{Entity, World};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

params! {
    /// Of the shader `soft`. The color, the metal and the light of its own belong to the copy.
    struct Soft("soft") {
        unshaded: bool = false,
        normal_scale: f32 = 0.,
        /// For a figure, which has all of it here.
        alone: bool = false,
        /// The alpha is the blue of its own light.
        tint: Color = Color::WHITE,
        /// Metal, roughness, and the red and green of its own light.
        surface: Vec4 = Vec4::new(0., 1., 0., 0.),
        albedo_texture: Texture = white,
        normal_texture: Texture = white,
        metal_texture: Texture = white,
    }
}
params! {
    struct SoftGlass("soft_glass") {
        tint: Color = Color::WHITE,
    }
}
params! {
    struct Contact("contact") {
        radius: f32 = 0.5,
        strength: f32 = 1.,
    }
}

/// The color of a plane without a material.
const GROUND: Color = Color::rgb(0.6, 0.62, 0.64);

/// A mesh that many entities can share.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Form {
    /// Made for a side between 2^(n-1) and 2^n metres and scaled to the wanted size, so that all boxes are one
    /// mesh, but a hill is still round.
    Unit(Kind, i8),
    /// Of an exact size, with the numbers as bits. The last says how often a texture repeats.
    Exact(Kind, [u32; 5]),
    /// A surface of a model.
    Piece(String, u32, u32),
    /// The same with all that its own material can ask for.
    Whole(String, u32, u32),
    /// In place of a missing model.
    Missing,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Box,
    Rounded,
    Ball,
    Capsule,
    Cylinder,
    Cone,
    Torus,
    Plane,
    Wedge,
}

/// What entities have to share to be drawn at once.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    form: Form,
    skin: Skin,
    shadow: bool,
    /// Only its shadow is drawn.
    unseen: bool,
    /// Glass is sorted by distance, a mirrored mesh is turned inside out, and copies of a heavy one that are drawn at
    /// once would all be as fine as the nearest. So each has a node of its own.
    alone: Option<usize>,
    /// The first bit: it moves, and the decals on the scenery leave it out. The others: which of `Stage::alone` it is a
    /// part of, from 1, as a picture of one figure must not show another one of the same swords.
    apart: u32,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Skin {
    finish: Finish,
    texture: Option<String>,
    normal: Option<(String, u32)>,
    /// A material of a model, by its number, in place of all others.
    file: Option<(String, u32)>,
    /// What needs another shader, in place of the pictures above.
    rich: Option<Rich>,
}

struct Group {
    key: Key,
    /// How many entities have parts here.
    users: usize,
    glass: bool,
    /// How a flash is mixed into its copies.
    flash: Mix,
    mesh: render::Mesh,
    /// It is of a file and has coarser versions, which are chosen by how large the node is.
    levels: bool,
    material: render::Material,
    shadow: bool,
    unseen: bool,
    node: Option<NodeId>,
    /// Whose copies these are, by the place in `items`.
    owners: Vec<usize>,
    next: Vec<Instance>,
    /// Orders the groups by the state alone: the first entity, and which part of it.
    first: (usize, usize),
    apart: u32,
}

/// Where the color of a [`Flash`] goes.
#[derive(Clone, Copy, PartialEq)]
enum Mix {
    /// Into its own light, in place of the color.
    Light,
    /// Into the color, which is all there is.
    Color,
    /// The same for the material of a file, which has its own light and adds this one.
    Glow,
}

/// One mesh of an entity.
#[derive(Clone)]
struct Part {
    group: usize,
    place: Transform3D,
    color: Color,
    custom: [f32; 4],
    /// Of something that fades, and is no glass.
    look: Option<Arc<Material>>,
}

/// A mesh of an entity that fades. Its shadow is the one of its group.
struct Veil {
    look: Arc<Material>,
    left: Left,
    mesh: render::Mesh,
    material: render::Material,
    node: NodeId,
    owner: usize,
    place: Transform3D,
}

/// The same before it has a node: which entity and part, and what it needs.
type Faded = ((usize, usize), (Arc<Material>, Left, render::Mesh, usize, Transform3D));

struct Seen {
    entity: Entity,
    mesh: Mesh,
    material: Option<Material>,
    look: Option<Look>,
    sway: Option<Sway>,
    parts: Arc<[Part]>,
    bounds: Aabb,
    unseen: bool,
    fades: bool,
    apart: u32,
}

/// An entity with bones.
struct Dressed {
    model: String,
    material: Option<Material>,
    /// The same with all that the files of materials bring.
    whole: Option<Material>,
    look: Option<Look>,
    /// One for each surface, in place of those of the model.
    outfit: Vec<Option<render::Material>>,
    /// The color of a flash and its strength, and what the node wears meanwhile.
    flash: Option<([f32; 4], Vec<Option<render::Material>>)>,
    /// How much of it is left before the eye, and what it wears then.
    thin: Option<(f32, Vec<Option<render::Material>>)>,
    figure: Figure,
    mesh: render::Mesh,
    node: Option<NodeId>,
    owner: usize,
    place: Transform3D,
    unseen: bool,
}
impl Dressed {
    /// What its node wears: one material for everything, or one for each surface.
    fn worn(&self, library: &Library) -> (Option<render::Material>, Vec<Option<render::Material>>) {
        match (&self.thin, &self.flash) {
            (Some((_, worn)), _) | (None, Some((_, worn))) => (None, worn.clone()),
            (None, None) => (self.whole.as_ref().map(|own| whole(own, library)), self.outfit.clone()),
        }
    }
}

/// A surface as it is in the picture, for somebody who asks what is there.
pub struct Shell<'a> {
    /// The place in `items`.
    pub owner: usize,
    pub place: Transform3D,
    pub points: Cow<'a, [Vec3]>,
    pub surface: &'a Surface,
    pub glass: bool,
}

/// What was drawn of an entity.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub entity: Entity,
    pub place: Transform3D,
    /// Before `place`.
    pub bounds: Aabb,
    /// A plane, which is probably the ground.
    pub flat: bool,
}
impl Item {
    pub fn around(&self) -> Aabb {
        around(self.place, self.bounds)
    }
}

/// The box around a box that was turned.
pub fn around(place: Transform3D, bounds: Aabb) -> Aabb {
    let first = place * bounds.get_endpoint(0);
    (1..8).fold(Aabb::new(first, Vec3::ZERO), |all, i| all.expand(place * bounds.get_endpoint(i)))
}

/// A surface of a model with its place in it.
struct Piece {
    form: Form,
    place: Transform3D,
    bounds: Aabb,
    look: Material,
    /// Its number in the file.
    material: Option<u32>,
    /// The surface with its own material, if `look` cannot tell all about that.
    own: Option<Own>,
}
struct Own {
    form: Form,
    file: (String, u32),
    /// It is mixed with what is behind it.
    glass: bool,
    /// Almost the same for the wind, whose shader wants a [`Material`].
    leaves: Option<Material>,
}

pub struct Stage {
    pub scene: Scene,
    pub items: Vec<Item>,
    meshes: HashMap<Form, render::Mesh>,
    skins: HashMap<Skin, render::Material>,
    models: HashMap<(String, String), Arc<Vec<Piece>>>,
    groups: Vec<Group>,
    keys: HashMap<Key, usize>,
    /// Groups with a rich material that nobody uses at the moment.
    spare: Vec<usize>,
    seen: Vec<Option<Seen>>,
    versions: [u64; 4],
    library: u32,
    /// One for each model with bones, with its materials. `None` after a fault.
    suits: HashMap<String, Option<(Suit, Vec<render::Material>)>>,
    /// The materials of a model in a [`Look`], by [`crate::dye::key`], and what the renderer has of those of a figure.
    clothes: HashMap<String, Arc<agentengine_assets::Model>>,
    /// The colors of a look for several models that one of them has, and what is wrong with those that nobody has.
    shared: BTreeMap<String, (BTreeSet<String>, BTreeMap<String, Fault>)>,
    outfits: HashMap<String, Vec<render::Material>>,
    figures: BTreeMap<Entity, Dressed>,
    /// The last is whether it stands still.
    lights: Vec<(Entity, NodeId, Option<(Light, bool)>)>,
    still: Still,
    contact: Option<(NodeId, render::Material, [f32; 2])>,
    waters: Waters,
    trails: Trails,
    /// Whether the entity that is arranged now belongs to those that decals leave out.
    apart: u32,
    pub scenery: Scenery,
    pub faults: Vec<Fault>,
    /// The first is so near to the camera that only its shadow is drawn, with all that belongs to it but the second.
    pub unseen: Option<[Entity; 2]>,
    /// The same for one that is near, but not that near, and how much of it is left.
    pub thin: Option<([Entity; 2], f32)>,
    /// Whether the entity that is arranged now is not drawn.
    is_unseen: bool,
    /// Whether somebody has a layer of its own.
    is_apart: bool,
    /// Who stands alone in a picture. It has to be known before `sync`.
    pub alone: Vec<Entity>,
    /// Things around this line fade, but for the one that is followed and the camera.
    pub fading: Option<(Line, [Entity; 2])>,
    veils: BTreeMap<(usize, usize), Veil>,
    /// Whether the entity that is arranged now fades.
    is_fading: bool,
    /// The boxes of roofs and storeys above whom the camera follows, and how much is left of them.
    over: Vec<(Aabb, f32)>,
    /// Emitters on one of them that is gone.
    pub gone: BTreeSet<Entity>,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            scene: Scene::new(),
            items: Vec::new(),
            meshes: HashMap::new(),
            skins: HashMap::new(),
            models: HashMap::new(),
            groups: Vec::new(),
            keys: HashMap::new(),
            spare: Vec::new(),
            seen: Vec::new(),
            versions: [u64::MAX; 4],
            library: 0,
            suits: HashMap::new(),
            clothes: HashMap::new(),
            shared: BTreeMap::new(),
            outfits: HashMap::new(),
            figures: BTreeMap::new(),
            lights: Vec::new(),
            still: Still::default(),
            contact: None,
            waters: Waters::default(),
            trails: Trails::default(),
            apart: 0,
            scenery: Scenery::default(),
            faults: Vec::new(),
            unseen: None,
            thin: None,
            is_unseen: false,
            is_apart: false,
            alone: Vec::new(),
            fading: None,
            veils: BTreeMap::new(),
            is_fading: false,
            over: Vec::new(),
            gone: BTreeSet::new(),
        }
    }
}

/// Whether anything in this world needs the renderer.
pub fn has_scene(world: &World) -> bool {
    world.first::<Mesh>().is_some()
        || world.first::<crate::Camera>().is_some()
        || world.first::<Light>().is_some()
        || world.first::<crate::Sky>().is_some()
        || world.first::<Animator>().is_some()
        || world.first::<Water>().is_some()
        || scenery::has_scenery(world)
        || world.all::<Emitter>().any(|(entity, _)| !agentengine_particles::is_flat(world, entity))
}

impl Stage {
    /// Take over what has changed. `exact` also puts everything into the order that follows from the state
    /// alone, whatever was drawn before, so that equal states give equal pictures.
    pub fn sync(
        &mut self,
        world: &World,
        places: &Places,
        weight: f64,
        figures: &[(Entity, Shown)],
        library: &Library,
        exact: bool,
    ) {
        if self.library != library.version() {
            self.forget();
            self.library = library.version();
        }
        let versions =
            [world.version::<Mesh>(), world.version::<Material>(), world.version::<Look>(), world.version::<Sway>()];
        // The versions of another world could be the same.
        let compare = exact || self.versions != versions;
        self.versions = versions;
        self.items.clear();
        for group in &mut self.groups {
            group.owners.clear();
            group.next.clear();
        }
        let hides = world.first::<Hidden>().is_some();
        let flashes = world.first::<Flash>().is_some();
        let painted = world.first::<agentengine_land::Decal>().is_some();
        let probed = world.first::<Probes>().is_some();
        let roofs = self.roofs(world, places, weight, library);
        self.gone.clear();
        if !self.over.is_empty() {
            let flames = world.all::<Emitter>().map(|(entity, _)| entity);
            self.gone = flames.filter(|one| self.over(places.global(world, *one, weight).origin) < 0.5).collect();
        }
        let mut faded = Vec::new();
        for (entity, mesh) in world.all::<Mesh>() {
            if hides && hidden(world, entity) {
                continue;
            }
            let index = entity.index();
            if self.seen.len() <= index {
                self.seen.resize_with(index + 1, || None);
            }
            let place = places.global(world, entity, weight);
            self.is_unseen = self.unseen.is_some_and(|ends| belongs(world, entity, ends));
            let thin = self.thin.filter(|(ends, _)| belongs(world, entity, *ends)).map(|(_, left)| left);
            let left = match thin {
                _ if self.is_unseen => 1.,
                Some(left) => left,
                None => self.left((world, places, weight), entity, mesh, &roofs, library),
            };
            let left = Left { part: left, sieve: thin.is_some() };
            self.is_fading = left.part < 0.995;
            self.is_unseen |= self.is_fading;
            let below = |one: &Entity| crate::portrait::is_below(world, entity, *one);
            let of = self.alone.iter().position(below).map_or(0, |at| at as u32 + 1);
            self.apart = of << 1 | u32::from(painted && scenery::is_mover(world, entity));
            let known = self.seen[index].as_ref().is_some_and(|seen| {
                seen.entity == entity
                    && (seen.unseen, seen.fades, seen.apart) == (self.is_unseen, self.is_fading, self.apart)
                    && (!compare
                        || seen.mesh == *mesh
                            && seen.material.as_ref() == world.get::<Material>(entity)
                            && seen.look.as_ref() == world.get::<Look>(entity)
                            && seen.sway.as_ref() == world.get::<Sway>(entity))
            });
            if !place.is_finite() {
                let fault = Fault::new(format!("the transform of `{}` is not finite", world.label(entity)));
                self.faults.push(fault.fix("look for a division by zero in `step`"));
                continue;
            }
            if !known {
                let (material, look) = (world.get::<Material>(entity), world.get::<Look>(entity));
                let sway = world.get::<Sway>(entity).copied();
                if let Some(old) = self.seen[index].take() {
                    self.release(&old.parts);
                }
                let (parts, bounds) = self.arrange(entity, mesh, material, (look, sway.as_ref()), place, library);
                parts.iter().for_each(|part| self.groups[part.group].users += 1);
                let (mesh, material, look) = (mesh.clone(), material.cloned(), look.cloned());
                let (unseen, fades, apart) = (self.is_unseen, self.is_fading, self.apart);
                self.seen[index] =
                    Some(Seen { entity, mesh, material, look, sway, parts, bounds, unseen, fades, apart });
            }
            let Some(seen) = &self.seen[index] else { continue };
            let owner = self.items.len();
            self.items.push(Item { entity, place, bounds: seen.bounds, flat: matches!(mesh, Mesh::Plane { .. }) });
            let flash = if flashes { flash(world, entity) } else { None };
            // The mesh around a lamp stands for its light, which goes on and off.
            let stands = probed && !world.has::<Light>(entity) && !scenery::is_mover(world, entity);
            for (nth, part) in seen.parts.iter().enumerate() {
                let group = &mut self.groups[part.group];
                let (color, custom) = flash.map_or((part.color, part.custom), |flash| lit(part, group.flash, flash));
                if group.next.is_empty() {
                    group.first = (index, nth);
                }
                if stands && !group.glass {
                    let copy = Instance { transform: place * part.place, color: part.color, custom: part.custom };
                    self.still.add(entity, (part.group, &group.mesh, &group.material, group.shadow), copy);
                }
                group.owners.push(owner);
                group.next.push(Instance { transform: place * part.place, color, custom });
                if let Some(look) = &part.look {
                    faded.push(((index, nth), (look.clone(), left, group.mesh.clone(), owner, place * part.place)));
                }
            }
        }
        self.dress(world, places, weight, figures, library, [hides, flashes]);
        for (known, lacks) in self.shared.values_mut() {
            for (color, mut fault) in std::mem::take(lacks) {
                fault.cause += ", and no other model with this `look` has it";
                self.faults.push(fault);
                known.insert(color);
            }
        }
        self.commit(exact, library);
        let mut changed = None;
        if probed {
            changed = self.still.commit(&mut self.scene).or(self.still.moved(world, places, weight));
        } else {
            self.still.clear(&mut self.scene);
        }
        self.veil(faded, exact, library);
        self.waters.sync(world, places, weight, hides, &mut self.scene, &mut self.items);
        self.trails.sync(world, places, weight, self.unseen, &mut self.scene);
        let lamp = self.shine(world, places, weight, hides);
        self.faults.extend(self.still.watch(world, changed.or(lamp)));
        let now = scenery::Now { world, places, weight, library, hides };
        let others = if painted { self.movers() } else { Vec::new() };
        self.scenery.sync(&now, &mut self.scene, &mut self.items, &mut self.faults, &others, exact);
    }

    /// The boxes around all parts of whatever has [`Fades`].
    fn roofs(&mut self, world: &World, places: &Places, weight: f64, library: &Library) -> BTreeMap<Entity, Aabb> {
        let mut all: BTreeMap<Entity, Aabb> = BTreeMap::new();
        self.over.clear();
        if self.fading.is_none() || world.first::<Fades>().is_none() {
            return all;
        }
        for (entity, mesh) in world.all::<Mesh>() {
            let Some((holder, _)) = veil::holder(world, entity) else { continue };
            let one = around(places.global(world, entity, weight), self.box_of(entity, mesh, library));
            if one.is_finite() {
                all.entry(holder).and_modify(|all| *all = all.merge(one)).or_insert(one);
            }
        }
        for (holder, whole) in &all {
            let (Some((line, _)), Some(own)) = (self.fading, world.get::<Fades>(*holder)) else { continue };
            let left = line.left_of(*own, *whole);
            if own.above && left < 1. {
                // Feet can be a little below a floor, and somebody can stand on a flat roof.
                let (low, high) = (Vec3::new(0., 0.1, 0.), Vec3::new(0., 0.6, 0.));
                self.over.push((Aabb::new(whole.position - low, whole.size + high), left));
            }
        }
        all
    }

    /// How much is left of what stands at this place, if that is on a roof or in a storey that fades.
    fn over(&self, at: Vec3) -> f32 {
        self.over.iter().filter(|(whole, _)| whole.has_point(at)).fold(1., |least, (_, left)| left.min(least))
    }

    /// How much is left of an entity that may be in the way.
    fn left(
        &mut self,
        (world, places, weight): (&World, &Places, f64),
        entity: Entity,
        mesh: &Mesh,
        roofs: &BTreeMap<Entity, Aabb>,
        library: &Library,
    ) -> f32 {
        let Some((line, [target, camera])) = self.fading else { return 1. };
        let place = places.global(world, entity, weight);
        if matches!(mesh, Mesh::Plane { .. }) || !place.is_finite() {
            return 1.;
        }
        // Whoever has bones is somebody, with all that they hold.
        let (mut above, mut somebody) = (Some(entity), None);
        while let Some(one) = above {
            if one == target || one == camera {
                return 1.;
            }
            if world.has::<Animator>(one) {
                somebody = Some(one);
            }
            above = world.parent(one);
        }
        if let Some(one) = somebody {
            return if self.over.is_empty() { 1. } else { self.over(places.global(world, one, weight).origin) };
        }
        let own = line.left(place, self.box_of(entity, mesh, library));
        if !roofs.is_empty()
            && let Some((holder, how)) = veil::holder(world, entity)
        {
            return roofs.get(&holder).map_or(1., |whole| {
                let left = line.left_of(how, *whole);
                if how.above && line.is_in(*whole) { left.min(own) } else { left }
            });
        }
        own.min(self.over(place.origin))
    }

    /// The box around a mesh, before its place.
    fn box_of(&mut self, entity: Entity, mesh: &Mesh, library: &Library) -> Aabb {
        let known = self.seen.get(entity.index()).and_then(Option::as_ref);
        if let Some(seen) = known.filter(|seen| seen.entity == entity && seen.mesh == *mesh) {
            return seen.bounds;
        }
        if let Mesh::Model { file, part } = mesh {
            let pieces = self.model(file, part, library);
            return pieces
                .iter()
                .map(|piece| around(piece.place, piece.bounds))
                .reduce(Aabb::merge)
                .unwrap_or_default();
        }
        box_of(mesh, library)
    }

    /// Give everything that fades a material of its own, in the order of the entities.
    fn veil(&mut self, faded: Vec<Faded>, exact: bool, library: &Library) {
        let mut old = std::mem::take(&mut self.veils);
        if exact {
            // Two at the same distance are drawn in the order in which they have come.
            for veil in std::mem::take(&mut old).into_values() {
                self.scene.remove(veil.node);
            }
        }
        for (key, (look, left, mesh, owner, place)) in faded {
            let known = old.remove(&key).and_then(|veil| {
                if veil.look == look && veil.mesh.same(&mesh) {
                    return Some(veil);
                }
                self.scene.remove(veil.node);
                None
            });
            let mut veil = known.unwrap_or_else(|| {
                let material = Rich::veil(&look, left, library);
                let node = self.scene.add(Node {
                    transform: place,
                    shadow: Shadow::Off,
                    upright_normals: true,
                    ..Node::from(mesh.clone()).material(material.clone())
                });
                Veil { look, left, mesh, material, node, owner, place }
            });
            if veil.left != left {
                Rich::fade(&veil.material, &veil.look, left, library);
            }
            if veil.place != place {
                self.scene[veil.node].transform = place;
            }
            (veil.left, veil.owner, veil.place) = (left, owner, place);
            self.veils.insert(key, veil);
        }
        for veil in old.into_values() {
            self.scene.remove(veil.node);
        }
    }

    /// The nodes of all that moves, with the boxes around them.
    fn movers(&self) -> Vec<(NodeId, Aabb)> {
        let around = |owner: usize| self.items.get(owner).map(Item::around);
        let figures = self.figures.values().filter_map(|one| Some((one.node?, around(one.owner)?)));
        let groups = self.groups.iter().filter(|group| group.apart & 1 > 0 && !group.glass).filter_map(|group| {
            let all = group.owners.iter().filter_map(|owner| around(*owner)).reduce(Aabb::merge);
            Some((group.node?, all?))
        });
        figures.chain(groups).collect()
    }

    /// Give every entity with bones its figure, in its pose.
    fn dress(
        &mut self,
        world: &World,
        places: &Places,
        weight: f64,
        figures: &[(Entity, Shown)],
        library: &Library,
        [hides, flashes]: [bool; 2],
    ) {
        let mut old = std::mem::take(&mut self.figures);
        for (entity, shown) in figures {
            let Some(animator) = world.get::<Animator>(*entity) else { continue };
            let place = places.global(world, *entity, weight);
            if hides && hidden(world, *entity) || !place.is_finite() {
                continue;
            }
            // Somebody with bones cannot fade.
            if self.over(place.origin) < 0.5 {
                continue;
            }
            let (material, look) = (world.get::<Material>(*entity), world.get::<Look>(*entity));
            let old = old.remove(entity).filter(|known| {
                known.model == animator.model && known.material.as_ref() == material && known.look.as_ref() == look
            });
            let known = old.or_else(|| self.tailor(&animator.model, material, look, library));
            let Some(mut dressed) = known else { continue };
            if let Err(fault) = dressed.figure.pose(&shown.matrices, &shown.morphs) {
                self.faults.push(fault);
            }
            (dressed.owner, dressed.place) = (self.items.len(), place);
            dressed.unseen = self.unseen.is_some_and(|ends| belongs(world, *entity, ends));
            self.flash(&mut dressed, if flashes { flash(world, *entity) } else { None }, library);
            let thin = self.thin.filter(|(ends, left)| *left < 0.995 && belongs(world, *entity, *ends));
            self.thin(&mut dressed, thin.map(|(_, left)| left), library);
            self.items.push(Item { entity: *entity, place, bounds: dressed.figure.bounds(), flat: false });
            self.figures.insert(*entity, dressed);
        }
        for node in old.into_values().filter_map(|dressed| dressed.node) {
            self.scene.remove(node);
        }
    }
    fn tailor(
        &mut self,
        model: &str,
        material: Option<&Material>,
        look: Option<&Look>,
        library: &Library,
    ) -> Option<Dressed> {
        if !self.suits.contains_key(model) {
            let made = figures::with_model(model, library, |file| {
                // Bones that only move what hangs on them, such as a coin that turns.
                if file.meshes.is_empty() && !file.animations.is_empty() {
                    return Ok(None);
                }
                let mut materials = soft_parts(file, library)?;
                // For what has none.
                materials.push(render::Material::new(Soft { alone: true, ..Soft::default() }));
                Ok(Some((models::skin(file, &materials)?, materials)))
            });
            let made = made.and_then(|made: Result<_, Fault>| {
                let named =
                    |fault: Fault| if fault.file.is_empty() { fault.at(format!("assets/{model}"), 0) } else { fault };
                made.map_err(|fault| self.faults.push(named(fault))).ok()?
            });
            self.suits.insert(model.to_owned(), made);
        }
        let worn = look.filter(|_| material.is_none()).and_then(|look| self.wear(model, look, library));
        if let Some((key, worn)) = worn.as_ref().filter(|(key, _)| !self.outfits.contains_key(key)) {
            let made = soft_parts(worn, library).map_err(|fault| self.faults.push(fault)).unwrap_or_default();
            self.outfits.insert(key.clone(), made);
        }
        let (suit, own) = self.suits.get(model)?.as_ref()?;
        let figure = suit.figure();
        let mesh = figure.mesh();
        let outfit = worn.and_then(|(key, _)| self.outfits.get(&key)).map(|outfit| {
            let other = |surface: &Surface| {
                let known = surface.material.as_ref()?;
                outfit.get(own.iter().position(|own| own.same(known))?).cloned()
            };
            mesh.surfaces().iter().map(other).collect()
        });
        Some(Dressed {
            model: model.to_owned(),
            material: material.cloned(),
            whole: material.map(|own| library.materials().whole(own).into_owned()),
            look: look.cloned(),
            outfit: outfit.unwrap_or_default(),
            flash: None,
            thin: None,
            mesh,
            figure,
            node: None,
            owner: 0,
            place: Transform3D::IDENTITY,
            unseen: false,
        })
    }

    /// The materials of a file in a look, and their name.
    fn wear(&mut self, file: &str, look: &Look, library: &Library) -> Option<(String, Arc<agentengine_assets::Model>)> {
        let key = dye::key(file, look);
        if let Some(known) = self.clothes.get(&key) {
            return Some((key, known.clone()));
        }
        let (worn, mut faults) = dye::wear(file, &*library.model(file)?, look, library);
        if look.shared {
            let (has, lacks) = self.shared.entry(dye::key("", look)).or_default();
            for color in look.colors.keys().filter(|color| !has.contains(*color)).cloned().collect::<Vec<_>>() {
                match faults.remove(&color) {
                    Some(fault) => drop(lacks.entry(color).or_insert(fault)),
                    None => {
                        lacks.remove(&color);
                        has.insert(color);
                    }
                }
            }
        } else {
            self.faults.extend(faults.into_values());
        }
        let worn = Arc::new(worn);
        self.clothes.insert(key.clone(), worn.clone());
        Some((key, worn))
    }

    /// Let a figure shine, or not any more. It has materials of its own meanwhile.
    fn flash(&mut self, one: &mut Dressed, flash: Option<[f32; 4]>, library: &Library) {
        if one.flash.as_ref().map(|(flash, _)| *flash) == flash {
            return;
        }
        let Some(flash) = flash else {
            one.flash = None;
            if let Some(node) = one.node {
                self.scene[node].surface_overrides.clone_from(&one.outfit);
                self.scene[node].material_override = one.whole.as_ref().map(|own| whole(own, library));
            }
            return;
        };
        let known = one.flash.take().map(|(_, worn)| worn).unwrap_or_default();
        let whole = one.whole.as_ref().map(|own| whole(own, library));
        let worn = one.mesh.surfaces().iter().enumerate().map(|(i, surface)| {
            let base = whole.as_ref().or(one.outfit.get(i).and_then(Option::as_ref)).or(surface.material.as_ref())?;
            shining(base, known.get(i).and_then(Option::as_ref), flash)
        });
        let worn: Vec<_> = worn.collect();
        if let Some(node) = one.node.filter(|_| known.is_empty()) {
            self.scene[node].surface_overrides.clone_from(&worn);
            self.scene[node].material_override = None;
        }
        one.flash = Some((flash, worn));
    }

    /// Take so much of a figure away that `left` stays, or give it all back. It has materials of its own meanwhile.
    fn thin(&mut self, one: &mut Dressed, left: Option<f32>, library: &Library) {
        if one.thin.is_none() && left.is_none() {
            return;
        }
        let known = one.thin.take().map(|(_, worn)| worn).unwrap_or_default();
        if let Some(left) = left {
            let (all, worn) = one.worn(library);
            let base = |i: usize| all.as_ref().or(worn.get(i).and_then(Option::as_ref));
            let worn = one.mesh.surfaces().iter().enumerate().map(|(i, surface)| {
                sieved(base(i).or(surface.material.as_ref())?, known.get(i).and_then(Option::as_ref), left)
            });
            one.thin = Some((left, worn.collect()));
        }
        let (material, worn) = one.worn(library);
        if let Some(node) = one.node {
            self.scene[node].material_override = material;
            self.scene[node].surface_overrides = worn;
        }
    }

    /// Files have changed.
    fn forget(&mut self) {
        let faults = std::mem::take(&mut self.faults);
        *self = Self { faults, ..Self::default() };
    }

    fn commit(&mut self, exact: bool, library: &Library) {
        if exact {
            let mut order: Vec<usize> = (0..self.groups.len()).filter(|i| !self.groups[*i].next.is_empty()).collect();
            order.sort_by_key(|i| self.groups[*i].first);
            let groups = order.iter().map(|i| self.groups[*i].node);
            let wanted: Vec<Option<NodeId>> = groups.chain(self.figures.values().map(|one| one.node)).collect();
            if !wanted.iter().copied().eq(self.scene.roots().iter().take(wanted.len()).map(|node| Some(*node))) {
                self.scene = Scene::new();
                self.lights.clear();
                self.contact = None;
                self.veils.clear();
                self.waters.forget();
                self.trails.forget();
                self.scenery.forget_nodes();
                self.still.forget_nodes();
                self.groups.iter_mut().for_each(|group| group.node = None);
                self.figures.values_mut().for_each(|one| one.node = None);
            }
            for i in order {
                self.groups[i].commit(&mut self.scene);
            }
        }
        for group in &mut self.groups {
            group.commit(&mut self.scene);
        }
        for one in self.figures.values_mut() {
            let casts = one.whole.as_ref().is_none_or(|own| own.shadow);
            let shadow = if !casts {
                Shadow::Off
            } else if one.unseen {
                Shadow::Only
            } else {
                Shadow::On
            };
            let node = one.node.unwrap_or_else(|| {
                let (material_override, surface_overrides) = one.worn(library);
                self.scene.add(Node { shadow, material_override, surface_overrides, ..Node::from(one.mesh.clone()) })
            });
            one.node = Some(node);
            if self.scene[node].transform != one.place {
                self.scene[node].transform = one.place;
            }
            if self.scene[node].shadow != shadow {
                self.scene[node].shadow = shadow;
            }
            let hides = one.unseen && !casts;
            if self.scene[node].visible == hides {
                self.scene[node].visible = !hides;
            }
        }
    }

    /// Gives back a lamp that has gone elsewhere and shines on the probes, although they take it for one that stands still.
    fn shine(&mut self, world: &World, places: &Places, weight: f64, hides: bool) -> Option<Entity> {
        let lamps: Vec<_> = world.all::<Light>().filter(|(entity, _)| !(hides && hidden(world, *entity))).collect();
        if !self.lights.iter().map(|(entity, ..)| *entity).eq(lamps.iter().map(|(entity, _)| *entity)) {
            for (_, node, _) in self.lights.drain(..) {
                self.scene.remove(node);
            }
            for (entity, _) in &lamps {
                self.lights.push((*entity, self.scene.add(render::Light::default()), None));
            }
        }
        let way = |light: &Light, place: &Transform3D| {
            (place.origin, light.range, light.spot.map(|angle| (angle, place.basis)))
        };
        let mut gone = None;
        for ((entity, light), (_, node, known)) in lamps.iter().zip(&mut self.lights) {
            let place = places.global(world, *entity, weight).orthonormalized();
            let left = self.over.iter().filter(|(whole, _)| whole.has_point(place.origin)).map(|(_, left)| *left);
            let light = Light { energy: light.energy * left.fold(1., f32::min), ..**light };
            let stands = world.first::<Probes>().is_some() && !scenery::is_mover(world, *entity);
            let now = Some((light, stands));
            if *known == now && self.scene[*node].transform == place {
                continue;
            }
            let node = &mut self.scene[*node];
            if let Some((old, true)) = known
                && stands
                && way(old, &node.transform) != way(&light, &place)
                && probes::reaches(world, places, weight, place.origin, light.range)
            {
                gone = Some(*entity);
            }
            *known = now;
            node.transform = place;
            node.layers = if stands { 1 | probes::LAYER } else { 1 };
            node.casts = light.shadow.then(LampShadow::default);
            node.content = Content::Light(render::Light {
                color: light.color,
                energy: light.energy,
                range: f64::from(light.range.max(0.06)),
                spot: light.spot.map(|angle| Spot { shadow: false, angle: angle.clamp(1., 89.), attenuation: 0.6 }),
                ..Default::default()
            });
        }
        gone
    }

    /// The lamps of the last picture, each as strong as it was there. One that is hidden is none.
    pub fn lamps(&self) -> impl Iterator<Item = (Entity, &Light)> {
        self.lights.iter().filter_map(|(entity, _, light)| Some((*entity, &light.as_ref()?.0)))
    }

    /// Everybody of these gets a layer of its own, from the second one on, for a picture without the rest.
    pub fn set_apart(&mut self, world: &World, all: &[Entity]) {
        if all.is_empty() && !std::mem::take(&mut self.is_apart) {
            return;
        }
        self.is_apart = !all.is_empty();
        let bits = |item: usize| {
            let own = |one: &Entity| crate::portrait::is_below(world, self.items[item].entity, *one);
            all.iter().enumerate().filter(|(_, one)| own(one)).fold(1, |bits, (i, _)| bits | 2 << i)
        };
        let figures = self.figures.values().filter_map(|one| Some((one.node?, bits(one.owner))));
        let of_group = |group: &Group| group.owners.iter().fold(1, |all, owner| all | bits(*owner));
        let groups = self.groups.iter().filter_map(|group| Some((group.node?, of_group(group))));
        for (node, layers) in figures.chain(groups).collect::<Vec<_>>() {
            if self.scene[node].layers != layers {
                self.scene[node].layers = layers;
            }
        }
    }

    /// Darken corners within this many metres. Zero strength is off.
    pub fn contact(&mut self, radius: f32, strength: f32) {
        if strength <= 0. {
            if let Some((node, ..)) = self.contact.take() {
                self.scene.remove(node);
            }
            return;
        }
        let wanted = [radius, strength];
        match &mut self.contact {
            Some((_, material, now)) => {
                if *now != wanted && material.set(Contact { radius, strength }).is_ok() {
                    *now = wanted;
                }
            }
            None => {
                let corners = [(-1., -1.), (3., -1.), (-1., 3.)].map(|(x, y)| Vec3::new(x, y, 0.));
                let Ok(mesh) = render::Mesh::single(Surface { positions: corners.into(), ..Surface::default() }) else {
                    return;
                };
                let material = render::Material::new(Contact { radius, strength });
                let node = self.scene.add(Node {
                    // It is always in the picture.
                    bounds: Some(Aabb::new(Vec3::splat(-1e6), Vec3::splat(2e6))),
                    priority: -1000,
                    shadow: Shadow::Off,
                    ..Node::from(mesh).material(material.clone())
                });
                self.contact = Some((node, material, wanted));
            }
        }
    }

    /// Before each picture: what is drawn for this eye and this many pixels.
    pub fn look(&mut self, eye: &crate::view::Eye, size: [u32; 2]) {
        self.scenery.look(eye, size, &mut self.scene);
    }

    /// Everything in the scene but large grounds, which would make the rest small.
    pub fn bounds(&self) -> Option<Aabb> {
        let join = |all: Option<Aabb>, one: Aabb| Some(all.map_or(one, |all| all.merge(one)));
        let things = self.items.iter().filter(|item| !item.flat).map(Item::around).fold(None, join);
        let grounds = self.items.iter().filter(|item| item.flat).map(Item::around);
        match things {
            None => grounds.fold(None, join),
            Some(things) => {
                // Up to the size of what stands on it, a ground belongs to the picture.
                let side = things.size.length().max(1.) * 1.6;
                Some(grounds.filter(|ground| ground.size.length() < side).fold(things, Aabb::merge))
            }
        }
    }

    /// Every surface of the scene. Of what is scattered only what is near the eye of the last picture.
    pub fn surfaces(&self) -> Vec<Shell<'_>> {
        self.surfaces_near(self.scenery.eye)
    }
    /// The same with what is scattered near another place.
    pub fn surfaces_near(&self, at: Vec3) -> Vec<Shell<'_>> {
        let mut all = Vec::new();
        for group in self.groups.iter().filter(|group| !group.unseen) {
            for (owner, copy) in group.owners.iter().zip(&group.next) {
                all.extend(group.mesh.surfaces().iter().map(|surface| Shell {
                    owner: *owner,
                    place: copy.transform,
                    points: Cow::Borrowed(&surface.positions),
                    surface,
                    glass: group.glass,
                }));
            }
        }
        for veil in self.veils.values() {
            all.extend(veil.mesh.surfaces().iter().map(|surface| Shell {
                owner: veil.owner,
                place: veil.place,
                points: Cow::Borrowed(&surface.positions),
                surface,
                glass: true,
            }));
        }
        for one in self.figures.values().filter(|one| !one.unseen) {
            let own = one.whole.as_ref().map(|own| matches!(own.finish, Finish::Glass | Finish::Tinted));
            let glass = |surface: &Surface| surface.material.as_ref().is_some_and(|m| m.shader() == "soft_model_blend");
            all.extend(one.mesh.surfaces().iter().enumerate().map(|(i, surface)| Shell {
                owner: one.owner,
                place: one.place,
                points: one.mesh.points(i),
                surface,
                glass: own.unwrap_or_else(|| glass(surface)),
            }));
        }
        all.extend(self.waters.surfaces().map(|(owner, surface)| Shell {
            owner,
            place: self.items[owner].place,
            points: Cow::Borrowed(&surface.positions),
            surface,
            glass: true,
        }));
        self.scenery.shells(at, &mut all);
        all
    }

    /// An entity has other parts now. A game may change a number of a material in every tick, and that has to find
    /// a group again and not make one more.
    fn release(&mut self, parts: &[Part]) {
        for part in parts {
            let group = &mut self.groups[part.group];
            group.users -= 1;
            if group.users == 0 && group.key.skin.rich.is_some() {
                self.spare.push(part.group);
            }
        }
    }

    /// Which meshes an entity consists of, with its bounds.
    fn arrange(
        &mut self,
        entity: Entity,
        mesh: &Mesh,
        material: Option<&Material>,
        (look, sway): (Option<&Look>, Option<&Sway>),
        place: Transform3D,
        library: &Library,
    ) -> (Arc<[Part]>, Aabb) {
        let named = material.map(|own| (library.materials(), own));
        let named = named.as_ref().map(|(all, own)| all.whole(own));
        let material = named.as_deref();
        let mut plain = Material::default();
        if let Mesh::Plane { .. } = mesh {
            plain.color = GROUND;
        }
        let own = material.unwrap_or(&plain);
        if let Mesh::Model { file, part } = mesh {
            let pieces = self.model(file, part, library);
            let worn = look.filter(|_| material.is_none()).and_then(|look| self.wear(file, look, library));
            let mut all: Option<Aabb> = None;
            let whole = pieces.iter().map(|piece| around(piece.place, piece.bounds)).reduce(|a, b| a.merge(b));
            let whole = whole.unwrap_or_default();
            let mut parts = Vec::with_capacity(pieces.len());
            for piece in pieces.iter() {
                let one = around(piece.place, piece.bounds);
                all = Some(all.map_or(one, |all| all.merge(one)));
                // The material of the entity takes the place of all that the file has.
                let own = piece.own.as_ref().filter(|_| material.is_none());
                let leaves = own.filter(|_| sway.is_some()).and_then(|own| match &worn {
                    Some((_, worn)) => leaves(worn, own.file.1 as usize),
                    None => own.leaves.clone(),
                });
                let own = own.filter(|_| leaves.is_none());
                parts.push(match own {
                    Some(own) => {
                        let file = worn.as_ref().map_or(own.file.clone(), |(key, _)| (key.clone(), own.file.1));
                        let file = Some(file);
                        let skin = Skin { finish: Finish::Lit, texture: None, normal: None, file, rich: None };
                        let group =
                            self.group(entity, own.form.clone(), piece.place, skin, (own.glass, true), place, library);
                        let worn = worn.as_ref().and_then(|(_, worn)| Some(still(worn, piece.material? as usize)));
                        let look = worn.as_ref().unwrap_or(&piece.look);
                        Part { group, place: piece.place, color: Color::WHITE, custom: [0.; 4], look: self.faded(look) }
                    }
                    None => {
                        let worn = worn.as_ref().and_then(|(_, worn)| Some(still(worn, piece.material? as usize)));
                        let look = material.or(leaves.as_ref()).or(worn.as_ref()).unwrap_or(&piece.look);
                        let (foot, height) = (whole.position.y.into(), whole.size.y.into());
                        let wind = sway.map(|sway| (sway, surface::rise(piece.place, foot, height)));
                        self.part(entity, piece.form.clone(), piece.place, look, wind, place, library)
                    }
                });
            }
            return (parts.into(), all.unwrap_or_default());
        }
        let (kind, size) = extent(mesh);
        let side = |v: f32| if v.is_finite() { v.abs().max(1e-5) } else { 1e-5 };
        let size = Vec3::new(side(size.x), side(size.y), side(size.z));
        // From three sides, all sizes of a shape can share one mesh.
        let textured = match Rich::new(own, None) {
            Some(rich) => rich.needs_uv(),
            None => own.texture.is_some() || own.normal.is_some(),
        };
        let repeat = if textured { 1. / own.tile.max(1e-3) } else { 1. };
        let bounds = Aabb::new(-size * 0.5, size);
        let unit = !textured && !matches!(kind, Kind::Rounded | Kind::Capsule | Kind::Torus);
        let (form, scale) = if unit {
            let scale = place.basis.get_scale().abs();
            let largest = f64::from(size.x.max(size.y).max(size.z) * scale.x.max(scale.y).max(scale.z));
            let level = largest.log2().ceil().clamp(-3., 12.) as i8;
            (Form::Unit(kind, level), size * (1. / 2f64.powi(level.into())))
        } else {
            let [a, b] = numbers(mesh);
            (Form::Exact(kind, [size.x, size.y + b, size.z, a, repeat].map(f32::to_bits)), Vec3::ONE)
        };
        if !self.meshes.contains_key(&form) {
            let made = match &form {
                Form::Unit(kind, level) => make(*kind, Vec3::splat(2f32.powi((*level).into())), [0.; 2], 1.),
                _ => make(kind, size, numbers(mesh), repeat.into()),
            };
            match made {
                Ok(made) => drop(self.meshes.insert(form.clone(), made)),
                Err(fault) => self.faults.push(fault),
            }
        }
        let scaled = Transform3D { basis: Basis::from_scale(scale), origin: Vec3::ZERO };
        let wind = sway.map(|sway| (sway, surface::rise(scaled, bounds.position.y.into(), bounds.size.y.into())));
        (Arc::new([self.part(entity, form, scaled, own, wind, place, library)]), bounds)
    }

    #[allow(clippy::too_many_arguments)]
    fn part(
        &mut self,
        entity: Entity,
        form: Form,
        offset: Transform3D,
        look: &Material,
        wind: Option<(&Sway, Vec4)>,
        place: Transform3D,
        library: &Library,
    ) -> Part {
        let glass = matches!(look.finish, Finish::Glass | Finish::Tinted);
        let rich = Rich::new(look, wind);
        let lit = look.finish == Finish::Lit && rich.is_none();
        let skin = Skin {
            finish: look.finish,
            texture: look.texture.clone().filter(|_| !glass && rich.is_none()),
            normal: look.normal.clone().filter(|_| lit).map(|file| (file, 1f32.to_bits())),
            file: None,
            rich,
        };
        let group = self.group(entity, form, offset, skin, (glass, look.shadow), place, library);
        let light = surface::light(look);
        let color = if glass { look.color } else { Color { a: light[2], ..look.color } };
        let custom = [look.metallic, look.roughness, light[0], light[1]];
        Part { group, place: offset, color, custom, look: self.faded(look) }
    }

    /// What the material of a veil needs to know, if there is to be one.
    fn faded(&self, look: &Material) -> Option<Arc<Material>> {
        let glass = matches!(look.finish, Finish::Glass | Finish::Tinted);
        (self.is_fading && !glass).then(|| Arc::new(look.clone()))
    }

    /// The group of all copies that are drawn at once.
    #[allow(clippy::too_many_arguments)]
    fn group(
        &mut self,
        entity: Entity,
        form: Form,
        offset: Transform3D,
        skin: Skin,
        (glass, shadow): (bool, bool),
        place: Transform3D,
        library: &Library,
    ) -> usize {
        let mirrored = (place * offset).basis.determinant() < 0.;
        let (shadow, unseen) = (shadow && !glass, self.is_unseen);
        let heavy = self.meshes.get(&form).is_some_and(|mesh| has_levels(&form, mesh) && triangles(mesh) >= HEAVY);
        let alone = (glass || mirrored || heavy).then_some(entity.index());
        let key = Key { form, skin, shadow, unseen, alone, apart: self.apart };
        if let Some(&group) = self.keys.get(&key) {
            self.spare.retain(|spare| *spare != group);
            return group;
        }
        if let Some(rich) = &key.skin.rich {
            let like = |i: &usize| self.groups[*i].key.is_like(&key);
            if let Some(at) = self.spare.iter().position(like) {
                let index = self.spare.swap_remove(at);
                let group = &mut self.groups[index];
                rich.update(&group.material, library);
                let old = std::mem::replace(&mut group.key, key.clone());
                self.keys.remove(&old);
                self.keys.insert(key, index);
                return index;
            }
        }
        let mesh = self.meshes.get(&key.form).or_else(|| self.meshes.get(&Form::Missing)).cloned();
        let mesh = mesh.unwrap_or_else(|| {
            let made = shapes::cuboid(Vec3::ONE, 1.).expect("a box is a mesh");
            self.meshes.insert(Form::Missing, made.clone());
            made
        });
        let material = self.skin(&key.skin, library);
        let (owners, next) = (Vec::new(), Vec::new());
        let flash = match key.skin.finish {
            _ if key.skin.file.is_some() => Mix::Glow,
            Finish::Lit => Mix::Light,
            Finish::Glass | Finish::Tinted | Finish::Unshaded => Mix::Color,
        };
        let (index, first) = (self.groups.len(), (0, 0));
        let levels = has_levels(&key.form, &mesh);
        self.keys.insert(key.clone(), index);
        self.groups.push(Group {
            key,
            users: 0,
            glass,
            flash,
            mesh,
            levels,
            material,
            shadow,
            unseen,
            node: None,
            owners,
            next,
            first,
            apart: self.apart,
        });
        self.groups.len() - 1
    }

    fn skin(&mut self, skin: &Skin, library: &Library) -> render::Material {
        // One for each group, because its numbers may change with that.
        if let Some(rich) = &skin.rich {
            return rich.material(library);
        }
        if let Some(known) = self.skins.get(skin) {
            return known.clone();
        }
        let from_file = skin.file.as_ref().and_then(|(file, i)| {
            // In a look, or as it is in the file.
            let file = self.clothes.get(file).cloned().or_else(|| library.model(file))?;
            let made = models::soft_material(&file, *i as usize, |path| Ok(library.texture(path)));
            made.map_err(|fault| self.faults.push(fault)).ok()
        });
        let made = match (from_file, skin.finish) {
            (Some(material), _) => material,
            (None, Finish::Glass | Finish::Tinted) => render::Material::new(SoftGlass::default()),
            (None, finish) => render::Material::new(Soft {
                unshaded: finish == Finish::Unshaded,
                normal_scale: skin.normal.as_ref().map_or(0., |(_, strength)| f32::from_bits(*strength)),
                albedo_texture: skin.texture.as_ref().map_or(Texture::White, |file| library.texture(file)),
                normal_texture: skin.normal.as_ref().map_or(Texture::White, |(file, _)| library.texture(file)),
                ..Soft::default()
            }),
        };
        self.skins.insert(skin.clone(), made.clone());
        made
    }

    /// The surfaces below one node of a model, or all of them.
    fn model(&mut self, file: &str, part: &str, library: &Library) -> Arc<Vec<Piece>> {
        let name = (file.to_owned(), part.to_owned());
        if let Some(known) = self.models.get(&name) {
            return known.clone();
        }
        let mut pieces = Vec::new();
        let model = library.model(file);
        if let Some(model) = &model {
            for (index, place) in shown_nodes(model, part) {
                let Some(mesh) = model.meshes.get(index as usize) else { continue };
                for (nth, surface) in mesh.surfaces.iter().enumerate() {
                    let form = Form::Piece(file.to_owned(), index, nth as u32);
                    if !self.meshes.contains_key(&form) {
                        match surface_mesh(model, surface, false) {
                            Ok(made) => drop(self.meshes.insert(form.clone(), made)),
                            Err(fault) => self.faults.push(fault.at(format!("assets/{file}"), 0)),
                        }
                    }
                    let own = surface.material.filter(|m| !is_plain(model, *m as usize)).map(|m| Own {
                        form: Form::Whole(file.to_owned(), index, nth as u32),
                        file: (file.to_owned(), m),
                        glass: model.finishes[m as usize].alpha == agentengine_assets::Alpha::Blend,
                        leaves: leaves(model, m as usize),
                    });
                    if let Some(own) = &own
                        && !self.meshes.contains_key(&own.form)
                        && let Ok(made) = surface_mesh(model, surface, true)
                    {
                        self.meshes.insert(own.form.clone(), made);
                    }
                    let look = surface.material.map(|m| still(model, m as usize)).unwrap_or_default();
                    let material = surface.material;
                    pieces.push(Piece { form, place, bounds: surface.bounds, look, material, own });
                }
            }
            if pieces.is_empty() {
                let names: Vec<&str> = model.nodes.iter().map(|node| node.name.as_str()).collect();
                self.faults.push(
                    Fault::new(format!("the model has no part `{part}` with a mesh"))
                        .at(format!("assets/{file}"), 0)
                        .fix(agentengine_reflect::closest(part, names.into_iter())),
                );
            }
        }
        if pieces.is_empty() {
            pieces.push(Piece {
                form: Form::Missing,
                place: Transform3D::IDENTITY,
                bounds: Aabb::new(Vec3::splat(-0.5), Vec3::ONE),
                look: Material::unshaded(Color::rgb(1., 0., 0.8)),
                material: None,
                own: None,
            });
        }
        let pieces = Arc::new(pieces);
        self.models.insert(name, pieces.clone());
        pieces
    }
}

impl Key {
    /// Whether only numbers of the material differ.
    fn is_like(&self, other: &Self) -> bool {
        let rich = match (&self.skin.rich, &other.skin.rich) {
            (Some(a), Some(b)) => a.is_like(b),
            _ => false,
        };
        rich && (&self.form, self.shadow, self.alone) == (&other.form, other.shadow, other.alone)
    }
}

impl Group {
    fn commit(&mut self, scene: &mut Scene) {
        if self.next.is_empty() {
            if let Some(node) = self.node.take() {
                scene.remove(node);
            }
            return;
        }
        let single = self.next.len() == 1 && (self.levels || self.next[0].transform.basis.determinant() < 0.);
        let place = if single { self.next[0].transform } else { Transform3D::IDENTITY };
        let copies =
            if single { vec![Instance { transform: Transform3D::IDENTITY, ..self.next[0] }] } else { Vec::new() };
        let copies = if single { &copies } else { &self.next };
        // The node does not know how large its copies are.
        let largest = |copy: &Instance| {
            copy.transform.basis.get_scale().to_array().into_iter().fold(0., |a: f32, b| a.max(b.abs()))
        };
        let bias = if self.levels && !single { copies.iter().map(largest).fold(0., f32::max).into() } else { 1. };
        if let Some(node) = self.node {
            let old = &scene[node];
            if old.transform == place
                && old.lod_bias == bias
                && matches!(&old.content, Content::MultiMesh(m) if m.instances == *copies)
            {
                return;
            }
            let node = &mut scene[node];
            (node.transform, node.lod_bias) = (place, bias);
            if let Content::MultiMesh(m) = &mut node.content {
                m.instances.clone_from(copies);
            }
            return;
        }
        self.node = Some(scene.add(Node {
            transform: place,
            lod_bias: bias,
            shadow: match (self.shadow, self.unseen) {
                (false, _) => Shadow::Off,
                (true, true) => Shadow::Only,
                (true, false) => Shadow::On,
            },
            visible: self.shadow || !self.unseen,
            upright_normals: true,
            ..Node::from(MultiMesh::new(self.mesh.clone(), copies.clone())).material(self.material.clone())
        }));
    }
}

/// The look of a surface in a file, for a model that stands still, as far as an entity can say the same.
fn still(file: &agentengine_assets::Model, i: usize) -> Material {
    let Some(m) = file.materials.get(i) else { return Material::default() };
    let none = agentengine_assets::Finish::default();
    let finish = file.finishes.get(i).unwrap_or(&none);
    // Light in a file is linear and can be stronger than a color.
    let (emission, energy) = finish.emission.map_or((m.color, m.glow), |light| {
        let strength = light.into_iter().fold(1., f32::max);
        let [r, g, b] = light.map(|part| part / strength);
        (Color::new(r, g, b, 1.).linear_to_srgb(), strength)
    });
    Material {
        color: m.color,
        metallic: m.metallic,
        roughness: m.roughness,
        emission,
        energy,
        finish: match finish.alpha {
            agentengine_assets::Alpha::Blend => Finish::Glass,
            _ if finish.unlit => Finish::Unshaded,
            _ => Finish::Lit,
        },
        texture: m.image.clone(),
        normal: m.normal_map.as_ref().map(|(file, _)| file.clone()),
        ..Material::default()
    }
}

/// The same for a surface with holes or two sides, as leaves have. Nothing if too much of it would be missing.
fn leaves(file: &agentengine_assets::Model, i: usize) -> Option<Material> {
    let (from, finish) = (file.materials.get(i)?, file.finishes.get(i)?);
    let cut = match finish.alpha {
        agentengine_assets::Alpha::Mask(cut) => (cut / from.color.a.max(1e-3)).clamp(0.01, 1.),
        // No holes, but both sides.
        agentengine_assets::Alpha::Opaque if finish.double_sided => 0.001,
        agentengine_assets::Alpha::Opaque => 0.,
        agentengine_assets::Alpha::Blend => return None,
    };
    if finish.uv.is_some() || finish.occlusion_uv2 {
        return None;
    }
    // Without occlusion in the same picture nobody knows what its red says.
    let shade = finish.occlusion_image.as_ref().map(|(file, _)| file);
    let orm = finish.metallic_roughness_image.clone().filter(|file| Some(file) == shade);
    let still = still(file, i);
    Some(Material {
        roughness: if orm.is_some() { from.roughness * 0.6 } else { from.roughness },
        metallic: if finish.metallic_roughness_image.is_some() { 0. } else { from.metallic },
        orm,
        emission_texture: finish.emission_image.clone(),
        normal_strength: from.normal_map.as_ref().map_or(1., |(_, scale)| *scale),
        cut,
        ..still
    })
}

/// The material that somebody has given to a figure, for all of its parts.
fn whole(own: &Material, library: &Library) -> render::Material {
    if own.finish == Finish::Glass {
        return render::Material::new(SoftGlass { tint: own.color });
    }
    if let Some(rich) = Rich::new(own, None) {
        return rich.figure(own, library);
    }
    let texture = |file: &Option<String>| file.as_ref().map_or(Texture::White, |file| library.texture(file));
    let light = own.emission.srgb_to_linear();
    render::Material::new(Soft {
        unshaded: own.finish == Finish::Unshaded,
        normal_scale: if own.normal.is_some() { 1. } else { 0. },
        alone: true,
        albedo_texture: texture(&own.texture),
        normal_texture: texture(&own.normal),
        ..colors(own.color, [own.metallic, own.roughness], [light.r, light.g, light.b].map(|v| v * own.energy))
    })
}

fn colors(color: Color, [metallic, roughness]: [f32; 2], light: [f32; 3]) -> Soft {
    // The shader gets it as it is, because the alpha is no alpha.
    let tint = Color { a: light[2], ..color };
    Soft { tint, surface: Vec4::new(metallic, roughness, light[0], light[1]), ..Soft::default() }
}

/// Whether a material of a file is one that a [`Material`] can tell all about, see [`still`].
fn is_plain(file: &agentengine_assets::Model, i: usize) -> bool {
    file.finishes.get(i).is_none_or(|finish| {
        let (emission, unlit) = (finish.emission, finish.unlit);
        *finish == agentengine_assets::Finish { emission, unlit, ..agentengine_assets::Finish::default() }
    })
}

/// The materials of a figure under the same light as everything else.
fn soft_parts(file: &agentengine_assets::Model, library: &Library) -> Result<Vec<render::Material>, Fault> {
    (0..file.materials.len()).map(|i| soft_part(file, i, library)).collect()
}
fn soft_part(file: &agentengine_assets::Model, i: usize, library: &Library) -> Result<render::Material, Fault> {
    let (material, none) = (&file.materials[i], agentengine_assets::Finish::default());
    let finish = file.finishes.get(i).unwrap_or(&none);
    let texture = |file: Option<&String>| file.map_or(Texture::White, |file| library.texture(file));
    let simple = agentengine_assets::Finish {
        emission: finish.emission,
        metallic_roughness_image: finish.metallic_roughness_image.clone(),
        unlit: finish.unlit,
        ..agentengine_assets::Finish::default()
    };
    // Holes, glass and most images need more than the shader of all others.
    if *finish != simple {
        return models::soft_material(file, i, |path| Ok(library.texture(path)));
    }
    let shines = material.color.srgb_to_linear();
    let shines = finish.emission.unwrap_or([shines.r, shines.g, shines.b].map(|part| part * material.glow));
    Ok(render::Material::new(Soft {
        unshaded: finish.unlit,
        normal_scale: material.normal_map.as_ref().map_or(0., |(_, scale)| *scale),
        alone: true,
        albedo_texture: texture(material.image.as_ref()),
        normal_texture: texture(material.normal_map.as_ref().map(|(path, _)| path)),
        metal_texture: texture(finish.metallic_roughness_image.as_ref()),
        ..colors(material.color, [material.metallic, material.roughness], shines)
    }))
}

/// The color of a flash of an entity or of what it hangs on, in linear light, and how much of it is seen.
fn flash(world: &World, entity: Entity) -> Option<[f32; 4]> {
    let mut next = Some(entity);
    while let Some(one) = next {
        if let Some(flash) = world.get::<Flash>(one) {
            let color = flash.color.srgb_to_linear();
            return Some([color.r, color.g, color.b, flash.strength() * color.a]);
        }
        next = world.parent(one);
    }
    None
}

/// A color that goes over into that of a flash.
fn mixed(color: Color, [r, g, b, part]: [f32; 4]) -> Color {
    let to = Color::new(r, g, b, 1.).linear_to_srgb();
    let mix = |a: f32, b: f32| a + (b - a) * part;
    Color { r: mix(color.r, to.r), g: mix(color.g, to.g), b: mix(color.b, to.b), a: color.a }
}
/// Light of its own that takes the place of the color.
fn lighter(light: [f32; 3], [r, g, b, part]: [f32; 4]) -> [f32; 3] {
    [(light[0], r), (light[1], g), (light[2], b)].map(|(own, new)| own + (new - own) * part)
}
fn darker(color: Color, part: f32) -> Color {
    Color { r: color.r * (1. - part), g: color.g * (1. - part), b: color.b * (1. - part), a: color.a }
}

/// The color and the numbers of a copy in a flash.
fn lit(part: &Part, mix: Mix, flash: [f32; 4]) -> (Color, [f32; 4]) {
    let [metal, rough, red, green] = part.custom;
    match mix {
        Mix::Glow => {
            let [r, g, b] = lighter([0.; 3], flash);
            (darker(part.color, flash[3]), [r, g, b, 0.])
        }
        Mix::Color => (mixed(part.color, flash), part.custom),
        Mix::Light => {
            let [r, g, b] = lighter([red, green, part.color.a], flash);
            (Color { a: b, ..darker(part.color, flash[3]) }, [metal, rough, r, g])
        }
    }
}

/// A material of a figure in a flash, as a new one or written into one that it had before.
fn shining(base: &render::Material, known: Option<&render::Material>, flash: [f32; 4]) -> Option<render::Material> {
    fn put<P: render::Params>(params: P, known: Option<&render::Material>) -> render::Material {
        match known {
            Some(known) if known.set(params.clone()).is_ok() => known.clone(),
            _ => render::Material::new(params),
        }
    }
    if let Some(own) = base.get::<Soft>() {
        if own.unshaded {
            return Some(put(Soft { tint: Color { a: own.tint.a, ..mixed(own.tint, flash) }, ..own }, known));
        }
        let [r, g, b] = lighter([own.surface.z, own.surface.w, own.tint.a], flash);
        let tint = Color { a: b, ..darker(own.tint, flash[3]) };
        return Some(put(Soft { tint, surface: Vec4::new(own.surface.x, own.surface.y, r, g), ..own }, known));
    }
    if let Some(own) = base.get::<SoftGlass>() {
        return Some(put(SoftGlass { tint: mixed(own.tint, flash) }, known));
    }
    macro_rules! rich {
        ($($look:ident)+) => {$(
            if let Some(own) = base.get::<models::$look>() {
                let light = own.emission.srgb_to_linear();
                let [r, g, b] = lighter([light.r, light.g, light.b], flash);
                let emission = Color::new(r, g, b, 1.).linear_to_srgb();
                return Some(put(models::$look { albedo: darker(own.albedo, flash[3]), emission, ..own }, known));
            }
        )+};
    }
    rich! { SoftLook SoftDoubleLook SoftCutLook SoftBlendLook }
    None
}

/// The same material with only a part of its pixels. What it cannot thin out stays as it is.
fn sieved(base: &render::Material, known: Option<&render::Material>, left: f32) -> Option<render::Material> {
    fn put<P: render::Params>(params: P, known: Option<&render::Material>) -> render::Material {
        match known {
            Some(known) if known.set(params.clone()).is_ok() => known.clone(),
            _ => render::Material::new(params),
        }
    }
    let gone = 1. - left;
    if let Some(own) = base.get::<Soft>() {
        let light = Color::new(own.surface.z, own.surface.w, own.tint.a, 1.).linear_to_srgb();
        let look = models::SoftLook {
            albedo: Color { a: 1., ..own.tint },
            emission: light,
            uv_x: Vec4::new(1., 0., 0., gone),
            metallic: own.surface.x,
            roughness: own.surface.y,
            normal_scale: own.normal_scale,
            normal_enabled: own.normal_scale > 0.,
            unlit: own.unshaded,
            albedo_texture: own.albedo_texture,
            normal_texture: own.normal_texture,
            metal_texture: own.metal_texture,
            ..models::SoftLook::default()
        };
        return Some(put(look, known));
    }
    macro_rules! looks {
        ($($look:ident)+) => {$(
            if let Some(own) = base.get::<models::$look>() {
                let uv_x = Vec4 { w: gone, ..own.uv_x };
                return Some(put(models::$look { uv_x, ..own }, known));
            }
        )+};
    }
    looks! { SoftLook SoftDoubleLook SoftCutLook SoftBlendLook }
    Some(base.clone())
}

/// Whether an entity is a part of the first one and not of the second.
pub fn belongs(world: &World, entity: Entity, [whole, but]: [Entity; 2]) -> bool {
    let mut next = Some(entity);
    while let Some(one) = next {
        if one == whole || one == but {
            return one == whole;
        }
        next = world.parent(one);
    }
    false
}

pub fn hidden(world: &World, entity: Entity) -> bool {
    let mut next = Some(entity);
    while let Some(one) = next {
        if world.has::<Hidden>(one) {
            return true;
        }
        next = world.parent(one);
    }
    false
}

/// The nodes of a model below the one with the name `part`, or all, that have a mesh. A part is drawn where the entity
/// is, not where it lies in the file.
fn shown_nodes(model: &agentengine_assets::Model, part: &str) -> Vec<(u32, Transform3D)> {
    let mut places: Vec<(Transform3D, bool)> = Vec::with_capacity(model.nodes.len());
    let mut all = Vec::new();
    for node in &model.nodes {
        let above = node.parent.and_then(|parent| places.get(parent as usize).copied());
        let named = node.name == part;
        let place = match above {
            _ if named && !part.is_empty() => Transform3D::IDENTITY,
            Some((above, _)) => above * node.transform,
            None => node.transform,
        };
        let shown = named || part.is_empty() || above.is_some_and(|(_, shown)| shown);
        places.push((place, shown));
        all.extend(node.mesh.filter(|_| shown && node.visible).map(|mesh| (mesh, place)));
    }
    all
}

/// The box around a mesh, before its place, for somebody who has no stage.
pub fn box_of(mesh: &Mesh, library: &Library) -> Aabb {
    let Mesh::Model { file, part } = mesh else {
        let (_, size) = extent(mesh);
        return Aabb::new(-size * 0.5, size);
    };
    let Some(model) = library.model(file) else { return Aabb::default() };
    let all = shown_nodes(&model, part).into_iter();
    let all = all.filter_map(|(mesh, place)| Some(around(place, model.meshes.get(mesh as usize)?.bounds)));
    all.reduce(Aabb::merge).unwrap_or_default()
}

/// The kind of a shape and the sides of the box around it.
fn extent(mesh: &Mesh) -> (Kind, Vec3) {
    let round = |radius: f32, height: f32| Vec3::new(radius * 2., height, radius * 2.);
    match mesh {
        Mesh::Box { size } => (Kind::Box, *size),
        Mesh::RoundedBox { size, .. } => (Kind::Rounded, *size),
        Mesh::Ball { radius } => (Kind::Ball, Vec3::splat(radius * 2.)),
        Mesh::Capsule { radius, height } => (Kind::Capsule, round(*radius, height.max(radius * 2.))),
        Mesh::Cylinder { radius, height } => (Kind::Cylinder, round(*radius, *height)),
        Mesh::Cone { radius, height } => (Kind::Cone, round(*radius, *height)),
        Mesh::Torus { radius, thickness } => (Kind::Torus, round(radius + thickness, thickness * 2.)),
        Mesh::Plane { size } => (Kind::Plane, Vec3::new(size.x, 0., size.y)),
        Mesh::Wedge { size } => (Kind::Wedge, *size),
        Mesh::Model { .. } => (Kind::Box, Vec3::ONE),
    }
}

/// What the box around it does not tell.
fn numbers(mesh: &Mesh) -> [f32; 2] {
    match mesh {
        Mesh::RoundedBox { radius, .. } => [*radius, 0.],
        Mesh::Torus { radius, thickness } => [*radius, *thickness],
        _ => [0.; 2],
    }
}

fn make(kind: Kind, size: Vec3, [a, b]: [f32; 2], repeat: f64) -> agentengine_core::Result<render::Mesh> {
    let (radius, height) = (size.x() * 0.5, size.y());
    match kind {
        Kind::Box => shapes::cuboid(size, repeat),
        Kind::Rounded => shapes::rounded(size, a.into(), repeat),
        Kind::Ball => shapes::ball(radius, repeat),
        Kind::Capsule => shapes::capsule(radius, height, repeat),
        Kind::Cylinder => shapes::cylinder(radius, height, repeat),
        Kind::Cone => shapes::cone(radius, height, repeat),
        Kind::Torus => shapes::torus(a.into(), b.into(), repeat),
        Kind::Plane => shapes::plane(Vec2::new(size.x, size.z), repeat),
        Kind::Wedge => shapes::wedge(size, repeat),
    }
}

/// A surface with more triangles than this is worth a draw for each of its copies.
const HEAVY: usize = 2000;

fn triangles(mesh: &render::Mesh) -> usize {
    mesh.surfaces().iter().map(|surface| surface.indices.len() / 3).sum()
}

fn has_levels(form: &Form, mesh: &render::Mesh) -> bool {
    matches!(form, Form::Piece(..) | Form::Whole(..)) && mesh.surfaces().iter().any(|surface| !surface.lods.is_empty())
}

pub fn surface_mesh(
    model: &agentengine_assets::Model,
    surface: &agentengine_assets::Surface,
    whole: bool,
) -> agentengine_core::Result<render::Mesh> {
    // The shader `soft` has another use for the alpha.
    let color =
        |c: [u8; 4]| Color::from_rgba8(c[0].into(), c[1].into(), c[2].into(), if whole { c[3].into() } else { 255 });
    let colors = model.colors(surface).into_iter().map(color);
    let positions = model.points(surface);
    let normals = model.directions(surface);
    let uv = model.uvs(surface);
    let indices = model.corners(surface.first_index, surface.indices);
    let tangents = tangents(&positions, &normals, &uv, &indices);
    let mut lods = Vec::new();
    let mut last = f32::INFINITY;
    for lod in &surface.lods {
        // No point of it is further off than one pixel, and most are off much less.
        let pixels = 1. / lod.edge.max(1e-6);
        if pixels < last && lod.indices > 0 {
            lods.push(render::Lod { pixels, indices: model.corners(lod.first_index, lod.indices) });
            last = pixels;
        }
    }
    render::Mesh::single(Surface {
        normals,
        tangents,
        colors: colors.collect(),
        uv,
        uv2: if whole { model.uvs2(surface) } else { Vec::new() },
        indices,
        lods,
        positions,
        ..Surface::default()
    })
}

/// Where the first side of a texture leads, for bumps.
fn tangents(points: &[Vec3], normals: &[Vec3], uv: &[Vec2], indices: &[u32]) -> Vec<Vec4> {
    if uv.len() != points.len() || normals.len() != points.len() {
        return Vec::new();
    }
    let mut sums = vec![(Vec3::ZERO, Vec3::ZERO); points.len()];
    for t in indices.chunks_exact(3) {
        let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
        let (e, f) = (points[b] - points[a], points[c] - points[a]);
        let (s, t) = (uv[b] - uv[a], uv[c] - uv[a]);
        let area = s.cross(t);
        if area.abs() < 1e-12 {
            continue;
        }
        let along = (e * t.y() - f * s.y()) / area;
        let across = (f * s.x() - e * t.x()) / area;
        for i in [a, b, c] {
            sums[i].0 += along;
            sums[i].1 += across;
        }
    }
    let make = |(normal, (along, across)): (&Vec3, &(Vec3, Vec3))| {
        let flat = *along - *normal * normal.dot(*along);
        let flat = if flat.length() < 1e-9 { normal.cross(Vec3::new(0.3, 0.5, 0.8)) } else { flat }.normalized();
        let side = if normal.cross(flat).dot(*across) < 0. { -1. } else { 1. };
        Vec4::new(flat.x, flat.y, flat.z, side)
    };
    normals.iter().zip(&sums).map(make).collect()
}

#[test]
fn a_model_that_stands_still_shines_as_its_file_says() {
    let plain: agentengine_assets::Material = serde_json::from_value(
        serde_json::json!({"name": "", "color": [1., 1., 1., 1.], "metallic": 0., "roughness": 1., "glow": 0.}),
    )
    .unwrap();
    let finish = |emission, unlit| agentengine_assets::Finish { emission, unlit, ..Default::default() };
    let mut file = agentengine_assets::Model::default();
    file.materials = vec![plain; 3];
    file.finishes = vec![finish(Some([4., 1., 0.]), false), finish(Some([0., 0.5, 0.]), true), finish(None, false)];
    let light = |i| {
        let look = still(&file, i);
        let color = look.emission.srgb_to_linear();
        ([color.r, color.g, color.b].map(|part| (part * look.energy * 100.).round() / 100.), look.finish)
    };
    assert_eq!(light(0), ([4., 1., 0.], Finish::Lit));
    assert_eq!(light(1), ([0., 0.5, 0.], Finish::Unshaded));
    assert_eq!(light(2).0, [0.; 3]);
}
