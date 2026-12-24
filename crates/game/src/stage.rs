//! Keeps the scene of the renderer like the world. Needs no graphics card.
use crate::figures;
use crate::library::Library;
use crate::look::{Finish, Hidden, Light, Material, Mesh};
use crate::places::Places;
use crate::shapes;
use agentengine_animation::{Animator, Shown};
use agentengine_core::{Aabb, Basis, Color, Fault, Transform3D, Vec2, Vec3, Vec4};
use agentengine_particles::Emitter;
use agentengine_render::{
    self as render, Content, Figure, Instance, LampShadow, MultiMesh, Node, NodeId, Scene, Shadow, Skin as Suit, Spot,
    Surface, Texture, models, params,
};
use agentengine_world::{Entity, World};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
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
    /// Glass is sorted by distance and a mirrored mesh is turned inside out, so each has a node of its own.
    alone: Option<usize>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Skin {
    finish: Finish,
    texture: Option<String>,
    normal: Option<(String, u32)>,
    /// A material of a model, by its number, in place of all others.
    file: Option<(String, u32)>,
}

struct Group {
    glass: bool,
    mesh: render::Mesh,
    material: render::Material,
    shadow: bool,
    node: Option<NodeId>,
    /// Whose copies these are, by the place in `items`.
    owners: Vec<usize>,
    next: Vec<Instance>,
    /// Orders the groups by the state alone: the first entity, and which part of it.
    first: (usize, usize),
}

/// One mesh of an entity.
#[derive(Clone)]
struct Part {
    group: usize,
    place: Transform3D,
    color: Color,
    custom: [f32; 4],
}

struct Seen {
    entity: Entity,
    mesh: Mesh,
    material: Option<Material>,
    parts: Arc<[Part]>,
    bounds: Aabb,
}

/// An entity with bones.
struct Dressed {
    model: String,
    material: Option<Material>,
    figure: Figure,
    mesh: render::Mesh,
    node: Option<NodeId>,
    owner: usize,
    place: Transform3D,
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
    /// The surface with its own material, if `look` cannot tell all about that.
    own: Option<Own>,
}
struct Own {
    form: Form,
    file: (String, u32),
    /// It is mixed with what is behind it.
    glass: bool,
}

pub struct Stage {
    pub scene: Scene,
    pub items: Vec<Item>,
    meshes: HashMap<Form, render::Mesh>,
    skins: HashMap<Skin, render::Material>,
    models: HashMap<(String, String), Arc<Vec<Piece>>>,
    groups: Vec<Group>,
    keys: HashMap<Key, usize>,
    seen: Vec<Option<Seen>>,
    versions: [u64; 2],
    library: u32,
    /// One for each model with bones. `None` after a fault.
    suits: HashMap<String, Option<Suit>>,
    figures: BTreeMap<Entity, Dressed>,
    lights: Vec<(Entity, NodeId, Option<Light>)>,
    contact: Option<(NodeId, render::Material, [f32; 2])>,
    pub faults: Vec<Fault>,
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
            seen: Vec::new(),
            versions: [u64::MAX; 2],
            library: 0,
            suits: HashMap::new(),
            figures: BTreeMap::new(),
            lights: Vec::new(),
            contact: None,
            faults: Vec::new(),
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
        let versions = [world.version::<Mesh>(), world.version::<Material>()];
        // The versions of another world could be the same.
        let compare = exact || self.versions != versions;
        self.versions = versions;
        self.items.clear();
        for group in &mut self.groups {
            group.owners.clear();
            group.next.clear();
        }
        let hides = world.first::<Hidden>().is_some();
        for (entity, mesh) in world.all::<Mesh>() {
            if hides && hidden(world, entity) {
                continue;
            }
            let index = entity.index();
            if self.seen.len() <= index {
                self.seen.resize_with(index + 1, || None);
            }
            let known = self.seen[index].as_ref().is_some_and(|seen| {
                seen.entity == entity
                    && (!compare || seen.mesh == *mesh && seen.material.as_ref() == world.get::<Material>(entity))
            });
            let place = places.global(world, entity, weight);
            if !place.is_finite() {
                let fault = Fault::new(format!("the transform of `{}` is not finite", world.label(entity)));
                self.faults.push(fault.fix("look for a division by zero in `step`"));
                continue;
            }
            if !known {
                let material = world.get::<Material>(entity);
                let (parts, bounds) = self.arrange(entity, mesh, material, place, library);
                self.seen[index] =
                    Some(Seen { entity, mesh: mesh.clone(), material: material.cloned(), parts, bounds });
            }
            let Some(seen) = &self.seen[index] else { continue };
            let owner = self.items.len();
            self.items.push(Item { entity, place, bounds: seen.bounds, flat: matches!(mesh, Mesh::Plane { .. }) });
            for (nth, part) in seen.parts.iter().enumerate() {
                let group = &mut self.groups[part.group];
                if group.next.is_empty() {
                    group.first = (index, nth);
                }
                group.owners.push(owner);
                group.next.push(Instance { transform: place * part.place, color: part.color, custom: part.custom });
            }
        }
        self.dress(world, places, weight, figures, library, hides);
        self.commit(exact, library);
        self.shine(world, places, weight, hides);
    }

    /// Give every entity with bones its figure, in its pose.
    fn dress(
        &mut self,
        world: &World,
        places: &Places,
        weight: f64,
        figures: &[(Entity, Shown)],
        library: &Library,
        hides: bool,
    ) {
        let mut old = std::mem::take(&mut self.figures);
        for (entity, shown) in figures {
            let Some(animator) = world.get::<Animator>(*entity) else { continue };
            let place = places.global(world, *entity, weight);
            if hides && hidden(world, *entity) || !place.is_finite() {
                continue;
            }
            let material = world.get::<Material>(*entity);
            let known = old
                .remove(entity)
                .filter(|known| known.model == animator.model && known.material.as_ref() == material)
                .or_else(|| self.tailor(&animator.model, material, library));
            let Some(mut dressed) = known else { continue };
            if let Err(fault) = dressed.figure.pose(&shown.matrices, &shown.morphs) {
                self.faults.push(fault);
            }
            (dressed.owner, dressed.place) = (self.items.len(), place);
            self.items.push(Item { entity: *entity, place, bounds: dressed.figure.bounds(), flat: false });
            self.figures.insert(*entity, dressed);
        }
        for node in old.into_values().filter_map(|dressed| dressed.node) {
            self.scene.remove(node);
        }
    }
    fn tailor(&mut self, model: &str, material: Option<&Material>, library: &Library) -> Option<Dressed> {
        if !self.suits.contains_key(model) {
            let made = figures::with_model(model, library, |file| {
                let count = file.materials.len();
                let mut materials: Vec<_> =
                    (0..count).map(|i| soft_part(file, i, library)).collect::<Result<_, _>>()?;
                // For what has none.
                materials.push(render::Material::new(Soft { alone: true, ..Soft::default() }));
                models::skin(file, &materials)
            });
            let made = made.and_then(|made| made.map_err(|fault| self.faults.push(fault)).ok());
            self.suits.insert(model.to_owned(), made);
        }
        let figure = self.suits.get(model)?.as_ref()?.figure();
        Some(Dressed {
            model: model.to_owned(),
            material: material.cloned(),
            mesh: figure.mesh(),
            figure,
            node: None,
            owner: 0,
            place: Transform3D::IDENTITY,
        })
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
            let node = *one.node.get_or_insert_with(|| {
                let material = one.material.as_ref();
                self.scene.add(Node {
                    shadow: if material.is_none_or(|own| own.shadow) { Shadow::On } else { Shadow::Off },
                    material_override: material.map(|own| whole(own, library)),
                    ..Node::from(one.mesh.clone())
                })
            });
            if self.scene[node].transform != one.place {
                self.scene[node].transform = one.place;
            }
        }
    }

    fn shine(&mut self, world: &World, places: &Places, weight: f64, hides: bool) {
        let lamps: Vec<_> = world.all::<Light>().filter(|(entity, _)| !(hides && hidden(world, *entity))).collect();
        if !self.lights.iter().map(|(entity, ..)| *entity).eq(lamps.iter().map(|(entity, _)| *entity)) {
            for (_, node, _) in self.lights.drain(..) {
                self.scene.remove(node);
            }
            for (entity, _) in &lamps {
                self.lights.push((*entity, self.scene.add(render::Light::default()), None));
            }
        }
        for ((entity, light), (_, node, known)) in lamps.iter().zip(&mut self.lights) {
            let place = places.global(world, *entity, weight).orthonormalized();
            let now = Some(**light);
            if *known == now && self.scene[*node].transform == place {
                continue;
            }
            *known = now;
            let node = &mut self.scene[*node];
            node.transform = place;
            node.casts = light.shadow.then(LampShadow::default);
            node.content = Content::Light(render::Light {
                color: light.color,
                energy: light.energy,
                range: f64::from(light.range.max(0.06)),
                spot: light.spot.map(|angle| Spot { shadow: false, angle: angle.clamp(1., 89.), attenuation: 0.6 }),
                ..Default::default()
            });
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

    /// Every surface of the scene.
    pub fn surfaces(&self) -> Vec<Shell<'_>> {
        let mut all = Vec::new();
        for group in &self.groups {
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
        for one in self.figures.values() {
            let own = one.material.as_ref().map(|own| own.finish == Finish::Glass);
            let glass = |surface: &Surface| surface.material.as_ref().is_some_and(|m| m.shader() == "soft_model_blend");
            all.extend(one.mesh.surfaces().iter().enumerate().map(|(i, surface)| Shell {
                owner: one.owner,
                place: one.place,
                points: one.mesh.points(i),
                surface,
                glass: own.unwrap_or_else(|| glass(surface)),
            }));
        }
        all
    }

    /// Which meshes an entity consists of, with its bounds.
    fn arrange(
        &mut self,
        entity: Entity,
        mesh: &Mesh,
        material: Option<&Material>,
        place: Transform3D,
        library: &Library,
    ) -> (Arc<[Part]>, Aabb) {
        let mut plain = Material::default();
        if let Mesh::Plane { .. } = mesh {
            plain.color = GROUND;
        }
        let own = material.unwrap_or(&plain);
        if let Mesh::Model { file, part } = mesh {
            let pieces = self.model(file, part, library);
            let mut all: Option<Aabb> = None;
            let mut parts = Vec::with_capacity(pieces.len());
            for piece in pieces.iter() {
                let one = around(piece.place, piece.bounds);
                all = Some(all.map_or(one, |all| all.merge(one)));
                // The material of the entity takes the place of all that the file has.
                let own = piece.own.as_ref().filter(|_| material.is_none());
                parts.push(match own {
                    Some(own) => {
                        let skin =
                            Skin { finish: Finish::Lit, texture: None, normal: None, file: Some(own.file.clone()) };
                        let group =
                            self.group(entity, own.form.clone(), piece.place, skin, (own.glass, true), place, library);
                        Part { group, place: piece.place, color: Color::WHITE, custom: [0.; 4] }
                    }
                    None => {
                        let look = material.unwrap_or(&piece.look);
                        self.part(entity, piece.form.clone(), piece.place, look, place, library)
                    }
                });
            }
            return (parts.into(), all.unwrap_or_default());
        }
        let (kind, size) = extent(mesh);
        let side = |v: f32| if v.is_finite() { v.abs().max(1e-5) } else { 1e-5 };
        let size = Vec3::new(side(size.x), side(size.y), side(size.z));
        let textured = own.texture.is_some() || own.normal.is_some();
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
        (Arc::new([self.part(entity, form, scaled, own, place, library)]), bounds)
    }

    fn part(
        &mut self,
        entity: Entity,
        form: Form,
        offset: Transform3D,
        look: &Material,
        place: Transform3D,
        library: &Library,
    ) -> Part {
        let glass = look.finish == Finish::Glass;
        let skin = Skin {
            finish: look.finish,
            texture: look.texture.clone().filter(|_| !glass),
            normal: look.normal.clone().filter(|_| look.finish == Finish::Lit).map(|file| (file, 1f32.to_bits())),
            file: None,
        };
        let group = self.group(entity, form, offset, skin, (glass, look.shadow), place, library);
        let light = look.emission.srgb_to_linear();
        let light = [light.r, light.g, light.b].map(|v| v * look.energy);
        let color = if glass { look.color } else { Color { a: light[2], ..look.color } };
        Part { group, place: offset, color, custom: [look.metallic, look.roughness, light[0], light[1]] }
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
        let shadow = shadow && !glass;
        let alone = (glass || mirrored).then_some(entity.index());
        let key = Key { form, skin, shadow, alone };
        if let Some(group) = self.keys.get(&key) {
            return *group;
        }
        let mesh = self.meshes.get(&key.form).or_else(|| self.meshes.get(&Form::Missing)).cloned();
        let mesh = mesh.unwrap_or_else(|| {
            let made = shapes::cuboid(Vec3::ONE, 1.).expect("a box is a mesh");
            self.meshes.insert(Form::Missing, made.clone());
            made
        });
        let material = self.skin(&key.skin, library);
        let (owners, next) = (Vec::new(), Vec::new());
        self.groups.push(Group { glass, mesh, material, shadow, node: None, owners, next, first: (0, 0) });
        self.keys.insert(key, self.groups.len() - 1);
        self.groups.len() - 1
    }

    fn skin(&mut self, skin: &Skin, library: &Library) -> render::Material {
        if let Some(known) = self.skins.get(skin) {
            return known.clone();
        }
        let from_file = skin.file.as_ref().and_then(|(file, i)| {
            let made = models::soft_material(&*library.model(file)?, *i as usize, |path| Ok(library.texture(path)));
            made.map_err(|fault| self.faults.push(fault)).ok()
        });
        let made = match (from_file, skin.finish) {
            (Some(material), _) => material,
            (None, Finish::Glass) => render::Material::new(SoftGlass::default()),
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
            let mut places: Vec<(Transform3D, bool)> = Vec::with_capacity(model.nodes.len());
            for node in &model.nodes {
                let above = node.parent.and_then(|parent| places.get(parent as usize).copied());
                let named = node.name == part;
                // A part is drawn where the entity is, not where it lies in the file.
                let place = match above {
                    _ if named && !part.is_empty() => Transform3D::IDENTITY,
                    Some((above, _)) => above * node.transform,
                    None => node.transform,
                };
                let shown = named || part.is_empty() || above.is_some_and(|(_, shown)| shown);
                places.push((place, shown));
                let Some(index) = node.mesh.filter(|_| shown && node.visible) else { continue };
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
                    });
                    if let Some(own) = &own
                        && !self.meshes.contains_key(&own.form)
                        && let Ok(made) = surface_mesh(model, surface, true)
                    {
                        self.meshes.insert(own.form.clone(), made);
                    }
                    let look = surface.material.map(|m| still(model, m as usize)).unwrap_or_default();
                    pieces.push(Piece { form, place, bounds: surface.bounds, look, own });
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
                own: None,
            });
        }
        let pieces = Arc::new(pieces);
        self.models.insert(name, pieces.clone());
        pieces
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
        let mirrored = self.next.len() == 1 && self.next[0].transform.basis.determinant() < 0.;
        let place = if mirrored { self.next[0].transform } else { Transform3D::IDENTITY };
        let copies =
            if mirrored { vec![Instance { transform: Transform3D::IDENTITY, ..self.next[0] }] } else { Vec::new() };
        let copies = if mirrored { &copies } else { &self.next };
        if let Some(node) = self.node {
            let old = &scene[node];
            if old.transform == place && matches!(&old.content, Content::MultiMesh(m) if m.instances == *copies) {
                return;
            }
            let node = &mut scene[node];
            node.transform = place;
            if let Content::MultiMesh(m) = &mut node.content {
                m.instances.clone_from(copies);
            }
            return;
        }
        self.node = Some(scene.add(Node {
            transform: place,
            shadow: if self.shadow { Shadow::On } else { Shadow::Off },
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

/// A material of an entity in place of those of its model with bones.
/// The material that somebody has given to a figure, for all of its parts.
fn whole(own: &Material, library: &Library) -> render::Material {
    if own.finish == Finish::Glass {
        return render::Material::new(SoftGlass { tint: own.color });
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

/// A material of a figure under the same light as everything else.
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

fn hidden(world: &World, entity: Entity) -> bool {
    let mut next = Some(entity);
    while let Some(one) = next {
        if world.has::<Hidden>(one) {
            return true;
        }
        next = world.parent(one);
    }
    false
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

fn surface_mesh(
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
        // Nobody sees less than half a pixel.
        let pixels = 0.5 / lod.edge.max(1e-6);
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
