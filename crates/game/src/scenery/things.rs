//! Trees, stones and other things of a scatter in the scene of the renderer: one assembly, whose parts the graphics
//! card culls and draws with fewer corners the further away they are.
use super::Now;
use crate::dye;
use crate::library::Library;
use crate::look::Look;
use crate::stage::{Item, Shell, around, surface_mesh};
use agentengine_core::{Aabb, Color, Fault, Transform3D, Vec3, Vec4};
use agentengine_land::{FORMS, Grown, Palette, Plant, Scatter, Thing, form};
use agentengine_render::{
    self as render, Assembly, Instance, Lod, Node, NodeId, Part, Scene, Shadow, Surface, Texture, params,
};
use agentengine_world::Entity;
use std::borrow::Cow;
use std::sync::Arc;

params! {
    struct Foliage("foliage") {
        eye: Vec3 = Vec3::ZERO,
        distance: f32 = 0.,
        wind: Vec4 = Vec4::ZERO,
        tint: Color = Color::WHITE,
        cover: Color = Color::TRANSPARENT,
        roughness: f32 = 0.9,
        metallic: f32 = 0.,
        bend: f32 = -1.,
        through: f32 = 0.35,
        faceted: bool = false,
        albedo_texture: Texture = white,
        heights: Texture = white,
    }
}

/// A shape that is copied: its surfaces with their places in it.
struct Shape {
    pieces: Vec<(render::Mesh, Transform3D)>,
    bounds: Aabb,
}

pub struct Wood {
    pub entity: Entity,
    scatter: Scatter,
    /// Other colors for its models.
    look: Option<Look>,
    hash: u64,
    library: u32,
    /// The ground, seen from the entity, so that both go together between two ticks.
    offset: Transform3D,
    place: Transform3D,
    shapes: Vec<Shape>,
    materials: Vec<render::Material>,
    sway: f32,
    things: Arc<Vec<Thing>>,
    bounds: Aabb,
    node: Option<NodeId>,
    owner: usize,
}

/// A form of the engine as a mesh.
fn made(plant: Plant, nth: u32, palette: Palette, material: &render::Material) -> Result<Shape, Fault> {
    let form = form(plant, nth, palette);
    // The renderer sees a triangle from the front if its corners go with the clock.
    let turned =
        |level: &Vec<u32>| level.as_chunks::<3>().0.iter().flat_map(|[a, b, c]| [*a, *c, *b]).collect::<Vec<_>>();
    let mut last = f32::INFINITY;
    let mut lods = Vec::new();
    for (level, error) in form.levels.iter().zip(&form.errors).skip(1).take(3) {
        let pixels = 0.7 / error.max(1e-4);
        if pixels < last {
            lods.push(Lod { pixels, indices: turned(level) });
            last = pixels;
        }
    }
    let mesh = render::Mesh::single(Surface {
        positions: form.points,
        normals: form.normals,
        colors: form.colors,
        indices: turned(&form.levels[0]),
        lods,
        material: Some(material.clone()),
        ..Surface::default()
    })?;
    let bounds = mesh.bounds();
    Ok(Shape { pieces: vec![(mesh, Transform3D::IDENTITY)], bounds })
}

/// The surfaces of a model, each with the look of its material, or of what it wears instead.
fn loaded(
    file: &str,
    look: &Foliage,
    wears: Option<&Look>,
    materials: &mut Vec<render::Material>,
    library: &Library,
    faults: &mut Vec<Fault>,
) -> Option<Shape> {
    let model = library.model(file)?;
    let worn = wears.map(|wears| {
        let (worn, wrong) = dye::wear(file, &model, wears, library);
        // Of several models each takes what it has.
        faults.extend(wrong.into_values().filter(|_| !wears.shared));
        worn.materials
    });
    let own: Vec<render::Material> = worn
        .as_ref()
        .unwrap_or(&model.materials)
        .iter()
        .map(|m| {
            render::Material::new(Foliage {
                tint: Color { a: 1., ..m.color },
                roughness: m.roughness,
                metallic: m.metallic,
                albedo_texture: m.image.as_ref().map_or(Texture::White, |file| library.texture(file)),
                ..look.clone()
            })
        })
        .collect();
    let plain = render::Material::new(look.clone());
    let mut pieces = Vec::new();
    let mut bounds: Option<Aabb> = None;
    let mut places: Vec<Transform3D> = Vec::with_capacity(model.nodes.len());
    for node in &model.nodes {
        let above = node.parent.and_then(|parent| places.get(parent as usize).copied());
        let place = above.map_or(node.transform, |above| above * node.transform);
        places.push(place);
        let Some(mesh) = node.mesh.filter(|_| node.visible).and_then(|mesh| model.meshes.get(mesh as usize)) else {
            continue;
        };
        for surface in &mesh.surfaces {
            let Ok(made) = surface_mesh(&model, surface, false) else { continue };
            let mut parts = made.surfaces().to_vec();
            for part in &mut parts {
                part.material = Some(surface.material.and_then(|m| own.get(m as usize)).unwrap_or(&plain).clone());
                part.lods.truncate(3);
            }
            let Ok(made) = render::Mesh::new(parts) else { continue };
            let one = around(place, surface.bounds);
            bounds = Some(bounds.map_or(one, |all| all.merge(one)));
            pieces.push((made, place));
        }
    }
    materials.extend(own);
    materials.push(plain);
    Some(Shape { pieces, bounds: bounds? })
}

impl Wood {
    pub fn new(
        entity: Entity,
        scatter: &Scatter,
        grown: &Grown<Vec<Thing>>,
        now: &Now,
        faults: &mut Vec<Fault>,
    ) -> Self {
        let library = now.library;
        let wears = now.world.get::<Look>(entity).cloned();
        let theirs = scatter.plant.palette();
        let palette = Palette {
            shade: scatter.color.unwrap_or(theirs.shade),
            tops: scatter.tops.or(scatter.color.map(|own| own.lightened(0.25))).unwrap_or(theirs.tops),
            ..theirs
        };
        let from_files = !scatter.models.is_empty();
        let moves = scatter.plant != Plant::Rock && !from_files;
        let sway = scatter.sway.unwrap_or(if moves { 1. } else { 0. });
        let look = Foliage {
            distance: scatter.distance,
            cover: scatter.cover_color.with_alpha(scatter.cover.into()),
            through: if moves { 0.35 } else { 0. },
            roughness: if scatter.plant == Plant::Rock { 0.85 } else { 0.95 },
            faceted: scatter.faceted,
            ..Foliage::default()
        };
        let mut materials = Vec::new();
        let mut shapes = Vec::new();
        if from_files {
            for file in &scatter.models {
                // The library tells what is wrong with a file.
                let look = Foliage { bend: 0.04, ..look.clone() };
                let shape = loaded(file, &look, wears.as_ref(), &mut materials, library, faults);
                shapes.push(shape.unwrap_or(Shape { pieces: Vec::new(), bounds: Aabb::default() }));
            }
        } else {
            let material = render::Material::new(look);
            for nth in 0..FORMS {
                match made(scatter.plant, nth, palette, &material) {
                    Ok(shape) => shapes.push(shape),
                    Err(fault) => faults.push(fault),
                }
            }
            materials.push(material);
        }
        let things = grown.what.clone();
        let mut bounds: Option<Aabb> = None;
        for thing in things.iter() {
            let Some(shape) = shapes.get(thing.kind as usize) else { continue };
            let size = f64::from(thing.size);
            // Turned any way, a thing stays within this box.
            let reach = shape.bounds.size.x.max(shape.bounds.size.z).max(shape.bounds.size.y * 0.4) * thing.size;
            let low = thing.at + Vec3::new(-reach, shape.bounds.position.y * thing.size, -reach);
            let one = Aabb::new(low, Vec3::new(reach * 2., 0., reach * 2.) + Vec3::UP * (shape.bounds.size.y() * size));
            bounds = Some(bounds.map_or(one, |all| all.merge(one)));
        }
        Self {
            entity,
            scatter: scatter.clone(),
            look: wears,
            hash: grown.hash,
            library: library.version(),
            offset: now.world.global(entity).affine_inverse() * grown.place,
            place: grown.place,
            shapes,
            materials,
            sway,
            things,
            bounds: bounds.unwrap_or_default(),
            node: None,
            owner: 0,
        }
    }
    pub fn fits(&self, entity: Entity, scatter: &Scatter, hash: u64, now: &Now) -> bool {
        self.entity == entity
            && self.hash == hash
            && self.scatter == *scatter
            && self.look.as_ref() == now.world.get::<Look>(entity)
            && self.library == now.library.version()
    }

    pub fn sync(&mut self, now: &Now, scene: &mut Scene, items: &mut Vec<Item>, faults: &mut Vec<Fault>) {
        let place = now.place(self.entity) * self.offset;
        self.owner = items.len();
        items.push(Item { entity: self.entity, place, bounds: self.bounds, flat: false });
        self.place = place;
        if let Some(node) = self.node {
            if scene[node].transform != place {
                scene[node].transform = place;
            }
            return;
        }
        let mut parts = Vec::with_capacity(self.things.len());
        for thing in self.things.iter() {
            let Some(shape) = self.shapes.get(thing.kind as usize) else { continue };
            // Lighter or darker, and a little warmer or colder.
            let ([light, warm], variety) = (thing.chance, self.scatter.variety);
            let light = 1. + (light - 0.5) * 0.42 * variety;
            let warm = (warm - 0.5) * 0.36 * variety;
            let color = Color::new(light * (1. + warm), light, light * (1. - warm), 1.);
            let custom = [thing.chance[0], thing.size, self.sway, 0.];
            let own = thing.place();
            for (mesh, within) in &shape.pieces {
                let instance = Instance { transform: own * *within, color, custom };
                parts.push(Part { mesh: mesh.clone(), instance });
            }
        }
        if parts.len() > Assembly::MAX {
            let cause = format!(
                "`{}` scatters {} parts of models, and {} is the most",
                now.world.label(self.entity),
                parts.len(),
                Assembly::MAX
            );
            faults.push(Fault::new(cause).fix("give it a smaller `density`, or models with fewer materials"));
            parts.truncate(Assembly::MAX);
        }
        let Ok(assembly) = Assembly::new(parts) else { return };
        self.node = Some(scene.add(Node {
            transform: place,
            shadow: if self.scatter.shadow { Shadow::On } else { Shadow::Off },
            // What the wind moves stays in its place for whoever looks past it.
            extra_cull_margin: if self.sway > 0. { 0.6 } else { 0. },
            ..Node::from(assembly)
        }));
    }

    pub fn look(&self, eye: Vec3, wind: Vec4) {
        let wind = Vec4::new(wind.x * self.sway, wind.y * self.sway, wind.z, 0.);
        for material in &self.materials {
            let known = material.get::<Foliage>();
            // Without a distance nobody asks where the eye is.
            let eye = if self.scatter.distance > 0. { eye } else { Vec3::ZERO };
            if known.is_some_and(|own| own.eye != eye || own.wind != wind) {
                // It has the type that it was made with.
                let _ = material.edit::<Foliage>(|own| (own.eye, own.wind) = (eye, wind));
            }
        }
    }
    pub fn node(&mut self) -> &mut Option<NodeId> {
        &mut self.node
    }

    /// Those near a place, with as few corners as they have.
    pub fn shells<'a>(&'a self, near: Vec3, all: &mut Vec<Shell<'a>>) {
        const MOST: usize = 4000;
        let near = self.place.affine_inverse() * near;
        let far = self.things.iter().enumerate().map(|(i, thing)| ((thing.at - near).length(), i));
        let mut some: Vec<(f64, usize)> = far.filter(|(far, _)| *far < 150.).collect();
        if some.len() > MOST {
            some.select_nth_unstable_by(MOST, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            some.truncate(MOST);
            some.sort_unstable_by_key(|(_, i)| *i);
        }
        for thing in some.into_iter().map(|(_, i)| &self.things[i]) {
            let Some(shape) = self.shapes.get(thing.kind as usize) else { continue };
            let own = self.place * thing.place();
            for (mesh, within) in &shape.pieces {
                all.extend(mesh.surfaces().iter().map(|surface| Shell {
                    owner: self.owner,
                    place: own * *within,
                    points: Cow::Borrowed(&surface.positions),
                    surface,
                    glass: false,
                }));
            }
        }
    }
}
