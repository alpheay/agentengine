//! What covers the ground, in the scene of the renderer: terrain, what grows on it, and decals.
mod decals;
mod grass;
mod patterns;
mod terrain;
mod things;
use crate::library::Library;
use crate::places::Places;
use crate::stage::{Item, Shell};
use crate::view::Eye;
use agentengine_core::{Aabb, Color, Fault, Transform3D, Vec2, Vec3, Vec4};
use agentengine_land::{Decal, Grass, Grounds, Scatter, Terrain, TerrainLook, Wind};
use agentengine_render::{NodeId, Scene};
use agentengine_world::{Entity, World};
use decals::Decals;
use grass::{Meadow, Plants};
use std::sync::Arc;
use terrain::{Grains, Land, Maps};
use things::Wood;

/// The state of a world for one picture.
pub struct Now<'a> {
    pub world: &'a World,
    pub places: &'a Places,
    pub weight: f64,
    pub library: &'a Library,
    pub hides: bool,
}
impl Now<'_> {
    fn place(&self, entity: Entity) -> Transform3D {
        self.places.global(self.world, entity, self.weight)
    }
    /// What a terrain is made of.
    fn look(&self, entity: Entity) -> TerrainLook {
        let own = self.world.get::<TerrainLook>(entity);
        own.map(|own| crate::materials::of_terrain(own, self.library)).unwrap_or_default()
    }
    fn shows(&self, entity: Entity) -> bool {
        !(self.hides && crate::stage::hidden(self.world, entity))
    }
}

fn largest(v: Vec3) -> f32 {
    v.x.abs().max(v.y.abs()).max(v.z.abs())
}

/// Where a picture is seen from.
pub struct Sight {
    eye: Eye,
    /// Metres that a pixel covers one metre in front of the eye, and those everywhere without perspective.
    detail: [f64; 2],
    /// Width by height.
    aspect: f64,
}
impl Sight {
    fn new(eye: &Eye, size: [u32; 2]) -> Self {
        let pixels = f64::from(size[1].max(1));
        let detail = match eye.lens.ortho {
            Some(height) => [0., f64::from(height) / pixels],
            None => [2. * eye.lens.half() / pixels, 0.],
        };
        Self { eye: *eye, detail, aspect: f64::from(size[0]) / pixels }
    }
    /// The eye in the space of something, and the size of a pixel there.
    fn within(&self, place: Transform3D) -> (Vec3, Vec2) {
        let scale = f64::from(largest(place.basis.get_scale())).max(1e-9);
        let eye = place.affine_inverse() * self.eye.place.origin;
        (eye, Vec2::new(self.detail[0] as f32, (self.detail[1] / scale) as f32))
    }
}

#[derive(Default)]
pub struct Scenery {
    maps: Vec<(u64, Arc<Maps>)>,
    grains: Grains,
    plants: Option<Plants>,
    lands: Vec<Land>,
    woods: Vec<Wood>,
    meadows: Vec<Meadow>,
    decals: Decals,
    /// Of the picture, also between two ticks, for what fades.
    pub tick: f64,
    /// Its direction on the ground times its strength, and how uneven it is.
    wind: Vec4,
    movers: Vec<(Vec3, f32)>,
    /// Of the last picture.
    pub eye: Vec3,
}

/// Whether an entity is a figure, moves by itself or says so, or is attached to something that does.
pub fn is_mover(world: &World, entity: Entity) -> bool {
    let mut next = Some(entity);
    while let Some(one) = next {
        let says = world.has::<agentengine_animation::Animator>(one) || world.has::<crate::Movable>(one);
        if says || crate::ground::moves(world, one) {
            return true;
        }
        next = world.parent(one);
    }
    false
}

/// Whether anything of a world is drawn from here.
pub fn has_scenery(world: &World) -> bool {
    world.first::<Terrain>().is_some() || grows(world) || world.first::<Decal>().is_some()
}

fn grows(world: &World) -> bool {
    world.first::<Scatter>().is_some() || world.first::<Grass>().is_some()
}

impl Scenery {
    /// Take over what has changed, see [`Stage::sync`](crate::stage::Stage::sync). `others` are nodes that decals on
    /// scenery leave out, with the boxes around them.
    pub fn sync(
        &mut self,
        now: &Now,
        scene: &mut Scene,
        items: &mut Vec<Item>,
        faults: &mut Vec<Fault>,
        others: &[(NodeId, Aabb)],
        exact: bool,
    ) {
        if !has_scenery(now.world) {
            self.clear(scene);
            return;
        }
        if now.world.first::<Terrain>().is_some() || grows(now.world) || !self.is_bare() {
            self.land(now, scene, items, faults, exact);
        }
        self.decals.sync(now, self.tick, scene, others);
        if exact && !self.in_order(scene) {
            self.decals.nodes(&mut |node| _ = scene.remove(node));
            self.decals.forget_nodes();
            self.decals.sync(now, self.tick, scene, others);
        }
    }

    fn is_bare(&self) -> bool {
        self.lands.is_empty() && self.woods.is_empty() && self.meadows.is_empty()
    }

    fn land(&mut self, now: &Now, scene: &mut Scene, items: &mut Vec<Item>, faults: &mut Vec<Fault>, exact: bool) {
        let wind = now.world.first::<Wind>().map_or_else(Wind::default, |(_, wind)| *wind);
        let (side, ahead) = f64::from(wind.toward).to_radians().sin_cos();
        let strength = f64::from(wind.strength);
        self.wind = Vec4::new((side * strength) as f32, (-ahead * strength) as f32, wind.gusts, 0.);
        let grounds = now.library.land().grounds(now.world, now.library);
        self.all(now, &grounds, scene, items, faults);
        if exact && !self.in_order(scene) {
            self.every_node(|node| _ = scene.remove(node));
            self.forget_nodes();
            self.all(now, &grounds, scene, &mut Vec::new(), faults);
        }
    }

    fn all(&mut self, now: &Now, grounds: &Grounds, scene: &mut Scene, items: &mut Vec<Item>, faults: &mut Vec<Fault>) {
        self.lands(now, grounds, scene, items);
        self.woods(now, grounds, scene, items, faults);
        self.meadows(now, grounds, scene, items);
    }

    fn lands(&mut self, now: &Now, grounds: &Grounds, scene: &mut Scene, items: &mut Vec<Item>) {
        let mut old = std::mem::take(&mut self.lands);
        self.maps.retain(|(hash, _)| grounds.0.iter().any(|ground| ground.hash == *hash));
        for ground in &grounds.0 {
            let maps = match self.maps.iter().find(|(hash, _)| *hash == ground.hash) {
                Some((_, known)) => known.clone(),
                None => {
                    let made = Arc::new(Maps::new(&ground.field));
                    self.maps.push((ground.hash, made.clone()));
                    made
                }
            };
            if !now.shows(ground.entity) {
                continue;
            }
            let look = now.look(ground.entity);
            let mut land = match old.iter().position(|land| land.fits(ground, &look, now)) {
                Some(known) => old.remove(known),
                None => Land::new(ground, look, maps, &mut self.grains, now),
            };
            land.sync(now, &ground.field, scene, items);
            self.lands.push(land);
        }
        for land in old {
            land.nodes.iter().for_each(|node| _ = scene.remove(*node));
        }
    }

    fn woods(
        &mut self,
        now: &Now,
        grounds: &Grounds,
        scene: &mut Scene,
        items: &mut Vec<Item>,
        faults: &mut Vec<Fault>,
    ) {
        let mut old = std::mem::take(&mut self.woods);
        for (entity, scatter) in now.world.all::<Scatter>() {
            if !scatter.prefabs.is_empty() || !now.shows(entity) {
                continue;
            }
            // `problems` tells if there is no ground.
            let Some(grown) = now.library.land().things(now.world, entity, grounds, now.library) else { continue };
            let mut wood = match old.iter().position(|wood| wood.fits(entity, scatter, grown.hash, now)) {
                Some(known) => old.remove(known),
                None => Wood::new(entity, scatter, &grown, now, faults),
            };
            wood.sync(now, scene, items, faults);
            self.woods.push(wood);
        }
        for mut wood in old {
            wood.node().take().into_iter().for_each(|node| _ = scene.remove(node));
        }
    }

    fn meadows(&mut self, now: &Now, grounds: &Grounds, scene: &mut Scene, items: &mut Vec<Item>) {
        let mut old = std::mem::take(&mut self.meadows);
        for (entity, grass) in now.world.all::<Grass>() {
            if !now.shows(entity) {
                continue;
            }
            let Some(grown) = now.library.land().cover(now.world, entity, grounds, now.library) else { continue };
            let ground =
                grown.ground.as_ref().and_then(|own| grounds.0.iter().find(|one| Arc::ptr_eq(&one.field, own)));
            let colors = ground.map(|ground| {
                let named = now.world.get::<TerrainLook>(ground.entity).is_some_and(|look| look.ground.like.is_some());
                let [ground, ..] = now.look(ground.entity).layers();
                let picture = ground.texture.as_ref().filter(|_| named);
                let mean = picture.map_or(Color::WHITE, |file| crate::materials::mean(file, now.library));
                [ground.color, ground.second].map(|own| own * mean)
            });
            let mut meadow = match old.iter().position(|meadow| meadow.fits(entity, grass, &grown, colors)) {
                Some(known) => old.remove(known),
                None => {
                    let hash = ground.map(|ground| ground.hash);
                    let maps = self.maps.iter().find(|(own, _)| Some(*own) == hash).map(|(_, maps)| &**maps);
                    let plants = self.plants.get_or_insert_with(Plants::default);
                    Meadow::new(entity, grass, &grown, maps, colors, plants)
                }
            };
            let place = ground.map_or(grown.place, |ground| now.place(ground.entity));
            meadow.sync(place, scene);
            // Its ground tells more about where it is than the grass does.
            meadow.owner = items.len();
            items.push(Item { entity, place, bounds: meadow.bounds(), flat: true });
            self.meadows.push(meadow);
        }
        for mut meadow in old {
            meadow.nodes(&mut |node| _ = scene.remove(node));
        }
        self.movers = if self.meadows.is_empty() { Vec::new() } else { grass::movers(now) };
    }

    fn every_node(&mut self, mut visit: impl FnMut(NodeId)) {
        self.lands.iter().flat_map(|land| &land.nodes).for_each(|node| visit(*node));
        self.woods.iter_mut().filter_map(|wood| *wood.node()).for_each(&mut visit);
        self.meadows.iter_mut().for_each(|meadow| meadow.nodes(&mut visit));
        self.decals.nodes(&mut visit);
    }
    /// Whether the nodes lie in the scene as they would if all of them were new.
    fn in_order(&mut self, scene: &Scene) -> bool {
        let mut wanted = Vec::new();
        self.every_node(|node| wanted.push(node));
        let mut roots = scene.roots().iter();
        wanted.iter().all(|node| roots.any(|root| root == node))
    }
    /// The scene is a new one.
    pub fn forget_nodes(&mut self) {
        self.lands.iter_mut().for_each(|land| land.nodes.clear());
        self.woods.iter_mut().for_each(|wood| *wood.node() = None);
        self.meadows.iter_mut().for_each(Meadow::forget_nodes);
        self.decals.forget_nodes();
    }
    fn clear(&mut self, scene: &mut Scene) {
        self.every_node(|node| _ = scene.remove(node));
        scene.again.clear();
        *self = Self::default();
    }

    /// Before each picture: how fine everything has to be for this eye.
    pub fn look(&mut self, eye: &Eye, size: [u32; 2], scene: &mut Scene) {
        let sight = Sight::new(eye, size);
        self.eye = eye.place.origin;
        self.lands.iter().for_each(|land| land.look(&sight));
        self.woods.iter().for_each(|wood| wood.look(self.eye, self.wind));
        self.meadows.iter_mut().for_each(|meadow| meadow.look(&sight, self.wind, &self.movers, scene));
    }

    pub fn shells<'a>(&'a self, near: Vec3, all: &mut Vec<Shell<'a>>) {
        all.extend(self.lands.iter().map(Land::shell));
        self.woods.iter().for_each(|wood| wood.shells(near, all));
    }
}
