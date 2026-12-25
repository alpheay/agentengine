//! Things that only stand in for real ones: figures of boxes and balls, the figure and the ground that every new game
//! begins with, and surfaces without a material.
use super::eye::belongs;
use super::text::whole;
use super::{Flaw, Flaws, Topic, kind};
use crate::Water;
use crate::inspect::Seen;
use crate::look::{Finish, Look, Material, Mesh};
use crate::motion::record::{figures, walk};
use crate::picture::Composed;
use crate::stage::Item;
use agentengine_animation::Animator;
use agentengine_canvas::Draw;
use agentengine_core::{Color, Vec3};
use agentengine_sprite::{Form, Shape2, Sight, Sprite, SpriteAnimation, Tilemap};
use agentengine_world::{Entity, World};
use std::collections::{BTreeMap, BTreeSet};

/// The pictures of the engine that are made to see sizes with.
const PATTERNS: [&str; 3] = ["checker", "grid", "dots"];
/// Metres. A smaller plane is no ground.
const GROUND: f32 = 8.;

/// How a surface looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Surface {
    /// Nobody has said how.
    None,
    /// The pattern of the engine.
    Pattern,
    /// One color.
    Plain,
    /// Somebody has made it.
    Made,
}

struct Share {
    cells: f64,
    first: (u64, String, [i32; 4]),
    surface: Surface,
}

#[derive(Default)]
pub struct Art {
    /// Of the pictures.
    size: [u32; 2],
    judged: BTreeSet<Entity>,
    /// What was found about an entity. It is told with the picture that shows it best.
    found: Vec<(Entity, Flaw)>,
    /// Where things were at first and in the last picture, to know what moves.
    first: BTreeMap<Entity, [Vec3; 2]>,
    /// What plain things take of the picture, by their kind.
    shares: BTreeMap<String, Share>,
    /// Of all pictures together: cells with something in them.
    cells: f64,
    /// Pictures of a flat world or a canvas alone, and those with an image in them.
    flat: [usize; 2],
    canvas: [usize; 2],
}

fn is_shape(mesh: &Mesh) -> bool {
    !matches!(mesh, Mesh::Model { .. })
}
fn shape_name(mesh: &Mesh) -> &'static str {
    match mesh {
        Mesh::Box { .. } | Mesh::RoundedBox { .. } => "box",
        Mesh::Ball { .. } => "ball",
        Mesh::Capsule { .. } => "capsule",
        Mesh::Cylinder { .. } => "cylinder",
        Mesh::Cone { .. } => "cone",
        Mesh::Torus { .. } => "ring",
        Mesh::Plane { .. } => "plane",
        Mesh::Wedge { .. } => "wedge",
        Mesh::Model { .. } => "model",
    }
}

fn surface(material: Option<&Material>) -> Surface {
    let Some(own) = material else { return Surface::None };
    if own.texture.as_deref().is_some_and(|name| PATTERNS.contains(&name)) && own.over.is_none() {
        return Surface::Pattern;
    }
    // A file of `assets/materials` has pictures, or somebody has chosen it.
    if own.like.is_some() {
        return Surface::Made;
    }
    let pictures = [&own.texture, &own.normal, &own.orm, &own.emission_texture, &own.height];
    let glows = own.emission != Color::BLACK || own.finish != Finish::Lit;
    if pictures.iter().any(|one| one.is_some()) || own.over.is_some() || own.vary != Material::default().vary || glows {
        return Surface::Made;
    }
    if *own == Material::default() { Surface::None } else { Surface::Plain }
}

impl Art {
    pub fn new(size: [u32; 2]) -> Self {
        Self { size, ..Self::default() }
    }

    /// The game has put these somewhere else, and they did not go there.
    pub fn cut(&mut self, cuts: &[Entity]) {
        self.first.retain(|entity, _| !cuts.contains(entity));
    }

    /// Another level has other things with the same numbers: then most of them are somewhere else at once.
    fn meet(&mut self, items: &[Item]) {
        let known: Vec<bool> = items
            .iter()
            .filter_map(|item| Some((self.first.get(&item.entity)?, item.around().get_center())))
            .map(|([_, last], now)| (now - *last).length() > 0.5)
            .collect();
        let moved = known.iter().filter(|moved| **moved).count();
        if moved >= 4 && moved * 2 > known.len() {
            self.first.clear();
        }
    }

    /// The same thing in another picture, where it may be larger.
    fn again(&mut self, entity: Entity, tick: u64, rect: Option<[i32; 4]>) {
        let [wide, high] = self.size.map(|side| side as i32);
        // Whoever stands right before the camera cannot be recognized.
        let whole = |[x, y, w, h]: &[i32; 4]| *x >= 0 && *y >= 0 && x + w <= wide && y + h <= high && h * 4 < high * 3;
        let size = |rect: Option<[i32; 4]>| {
            rect.map_or(0, |rect| i64::from(rect[2]) * i64::from(rect[3]) * if whole(&rect) { 100 } else { 1 })
        };
        for (_, flaw) in self.found.iter_mut().filter(|(one, _)| *one == entity) {
            if size(rect) > size(flaw.at) * 5 / 4 {
                (flaw.tick, flaw.at) = (tick, rect);
            }
        }
    }

    /// `seen` belongs to `items` one by one, and `cells` is how many the picture has.
    pub fn look(&mut self, world: &World, items: &[Item], seen: &[Seen], player: Option<Entity>, tick: u64) {
        self.meet(items);
        let figures = figures(world);
        let visible: BTreeMap<Entity, &Seen> = items
            .iter()
            .zip(seen)
            .filter(|(_, seen)| seen.visible > 0)
            .map(|(item, seen)| (item.entity, seen))
            .collect();
        let rect = |whole: &[Entity]| -> Option<[i32; 4]> {
            let all = whole.iter().filter_map(|entity| visible.get(entity)).map(|seen| seen.rect);
            all.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).map(self::whole)
        };
        for (figure, walks) in &figures {
            let own: Vec<Entity> = visible.keys().copied().filter(|one| belongs(world, *one, *walks)).collect();
            if own.is_empty() || self.judged.contains(walks) {
                self.again(*walks, tick, rect(&own));
                continue;
            }
            self.judged.insert(*walks);
            let is_player = player.is_some_and(|one| one == *walks || one == *figure || belongs(world, *figure, one));
            let label = world.label(*walks);
            let model = world.get::<Animator>(*figure).map(|animator| animator.model.clone()).unwrap_or_default();
            if model == "mannequin" {
                // Clothes, or a figure in another color, are already a decision.
                // They count too while something covers them.
                let worn = world.all::<Mesh>().any(|(one, _)| one != *figure && belongs(world, one, *walks));
                let dressed = worn || own.len() > 1 || world.has::<Look>(*figure);
                let dyed = world.has::<Material>(*figure);
                let weight = match (dressed, dyed, is_player) {
                    (true, ..) => 0.32,
                    (_, _, true) => 0.75,
                    (_, true, _) => 0.6,
                    _ => 0.65,
                };
                let more = if dressed { ", though it wears something" } else { "" };
                let flaw = Flaw::new(Topic::Art, "mannequin", weight, 0.97)
                    .at(tick, rect(&own))
                    .what(format!("`{label}` is the mannequin that every new game begins with{more}"))
                    .fix(
                        "give its `animator` the model of a person or creature of this game; graph and sounds can stay",
                    )
                    .seek("character");
                self.found.push((*walks, flaw.of(label)));
                continue;
            }
            let shapes: Vec<&Mesh> = own.iter().filter_map(|one| world.get::<Mesh>(*one)).collect();
            // Its model can be out of sight in this picture, while a ring at its feet is not.
            let has_model = !model.is_empty();
            if has_model || shapes.len() < own.len() || shapes.is_empty() || !shapes.iter().all(|mesh| is_shape(mesh)) {
                continue;
            }
            let mut kinds: Vec<&str> = shapes.iter().map(|mesh| shape_name(mesh)).collect();
            kinds.sort_unstable();
            kinds.dedup();
            // Many parts with care can be a style.
            let few = shapes.len() <= 3;
            let weight = if is_player { 0.9 } else { 0.75 } * if few { 1. } else { 0.5 };
            let flaw = Flaw::new(Topic::Art, "placeholder", weight, if few { 0.95 } else { 0.6 })
                .at(tick, rect(&own))
                .what(format!("the figure `{label}` is only made of plain shapes: {}", kinds.join(", ")))
                .fix("give it a model that moves: `animator = { model = \"NAME.glb\", graph = \"person\" }`")
                .seek("character");
            self.found.push((*walks, flaw.of(label)));
        }
        self.cells += seen.iter().map(|one| f64::from(one.visible)).sum::<f64>();
        for (item, seen) in items.iter().zip(seen).filter(|(_, seen)| seen.visible > 0) {
            let entity = item.entity;
            let Some(mesh) = world.get::<Mesh>(entity).filter(|mesh| is_shape(mesh)) else { continue };
            if figures.iter().any(|(_, walks)| belongs(world, entity, *walks)) {
                continue;
            }
            self.again(entity, tick, Some(self::whole(seen.rect)));
            let label = world.label(entity);
            let surface = surface(world.get::<Material>(entity));
            let size = item.around().size;
            let share = self.shares.entry(kind(&label).to_owned()).or_insert(Share {
                cells: 0.,
                first: (tick, label.clone(), self::whole(seen.rect)),
                surface,
            });
            share.cells += f64::from(seen.visible);
            let middle = item.around().get_center();
            let [first, last] = self.first.entry(entity).or_insert([middle; 2]);
            *last = middle;
            let first = *first;
            // Things that go around by themselves are what a player looks at.
            let goes = (middle - first).length() > 2. && world.parent(entity).is_none();
            let large = size.x.max(size.z) > 0.35 && size.x.max(size.y).max(size.z) < 6.;
            // Hoops around a barrel and a handle on a box are a drawing of a thing.
            let shapes = world.children(entity).iter().filter(|one| world.has::<Mesh>(**one)).count();
            let large = large && shapes < 2;
            if goes && large && surface != Surface::Made && self.judged.insert(entity) {
                let flaw = Flaw::new(Topic::Art, "placeholder", 0.45, 0.65)
                    .at(tick, Some(self::whole(seen.rect)))
                    .what(format!("`{label}` moves through the scene as a plain {}", shape_name(mesh)))
                    .fix("give it a model: `mesh.model.file = \"NAME.glb\"`")
                    .seek(format!("{} prop level", kind(&label)));
                self.found.push((entity, flaw.of(label.clone())));
            }
            let level = matches!(mesh, Mesh::Plane { .. }) || size.y < size.x.min(size.z) * 0.5;
            let ground = level && size.x.min(size.z) >= GROUND && middle.y - size.y * 0.5 < 1.;
            let ground = ground && !world.has::<Water>(entity);
            if ground && surface < Surface::Plain && self.judged.insert(entity) {
                let (what, weight) = match surface {
                    Surface::Pattern => ("has the pattern of the engine that is made to see sizes with", 0.55),
                    _ => ("is bare: it has no material, so it is grey", 0.6),
                };
                let flaw = Flaw::new(Topic::Art, "bare ground", weight, 0.95)
                    .at(tick, Some(self::whole(seen.rect)))
                    .what(format!("the ground `{label}` {what}"))
                    .fix("give it a `material` with a texture that repeats, or make a `terrain`")
                    .seek("material ground");
                self.found.push((entity, flaw.of(label)));
            }
        }
    }

    /// The same for a flat world.
    pub fn look_flat(&mut self, world: &World, seen: &[agentengine_sprite::Seen], player: Option<Entity>, tick: u64) {
        let shown = |one: &&agentengine_sprite::Seen| matches!(one.sight, Sight::Visible | Sight::Partly);
        let has_image = |entity: Entity| world.has::<Sprite>(entity) || world.has::<SpriteAnimation>(entity);
        // Things drawn from corners and lines are a style of their own.
        let drawn = |entity: Entity| {
            world.get::<Shape2>(entity).is_some_and(|one| matches!(one.form, Form::Polygon(_) | Form::Line { .. }))
        };
        let images = seen.iter().filter(shown).any(|one| has_image(one.entity) || world.has::<Tilemap>(one.entity))
            || seen.iter().filter(shown).filter(|one| drawn(one.entity)).count() >= 6;
        self.flat[0] += 1;
        self.flat[1] += usize::from(images);
        for one in seen.iter().filter(shown) {
            let is_player = player == Some(one.entity);
            let (at, end) = (one.rect.position, one.rect.end());
            self.again(one.entity, tick, Some(whole([at.x, at.y, end.x, end.y])));
            let figure = is_player || walk(world, one.entity).is_some();
            if !figure || !self.judged.insert(one.entity) {
                continue;
            }
            let own: Vec<&agentengine_sprite::Seen> =
                seen.iter().filter(|part| belongs(world, part.entity, one.entity)).collect();
            let shapes = own.iter().filter(|part| world.has::<Shape2>(part.entity)).count();
            if shapes == 0 || own.iter().any(|part| has_image(part.entity)) {
                continue;
            }
            let few = shapes <= 3;
            let weight = if is_player { 0.85 } else { 0.7 } * if few { 1. } else { 0.5 };
            // A game with no picture at all can be meant like that.
            let sure = if !few {
                0.6
            } else if images {
                0.95
            } else {
                0.7
            };
            let flaw = Flaw::new(Topic::Art, "placeholder", weight, sure)
                .of(one.name.clone())
                .at(tick, Some(whole([at.x, at.y, end.x, end.y])))
                .what(format!("the figure `{}` is only made of plain shapes", one.name))
                .fix("give it a `sprite` with a `sprite_animation`")
                .seek("person player sprite");
            self.found.push((one.entity, flaw));
        }
    }

    /// A game that draws everything itself. `own` is without the interface.
    pub fn look_at_canvas(&mut self, picture: &Composed, own: usize) {
        if own < 4 {
            return;
        }
        self.canvas[0] += 1;
        // Those of the interface too: a board can be a widget.
        let commands = &picture.canvas.commands[..picture.own];
        // Figures drawn from curves and corners are a style of their own.
        let image =
            commands.iter().any(|one| matches!(one, Draw::Image { .. } | Draw::Mesh { .. } | Draw::Polygon { .. }));
        self.canvas[1] += usize::from(image);
    }

    pub fn end(mut self, flaws: &mut Flaws) {
        for (_, flaw) in std::mem::take(&mut self.found) {
            if flaw.fault == "bare ground" {
                // One thing is told once.
                self.shares.remove(kind(&flaw.entity));
            }
            flaws.add(flaw);
        }
        let plain = |one: &&Share| one.surface < Surface::Made;
        let part = |one: &Share| one.cells / self.cells.max(1.);
        let all: f64 = self.shares.values().filter(plain).map(part).sum();
        // A game in one color each can be a style, but then not many things have none at all.
        let bare: f64 = self.shares.values().filter(|one| one.surface < Surface::Plain).map(part).sum();
        if all > 0.4 {
            let mut list: Vec<(&String, &Share)> = self.shares.iter().filter(|(_, one)| plain(one)).collect();
            list.sort_by(|a, b| b.1.cells.total_cmp(&a.1.cells));
            let named: Vec<String> =
                list.iter().take(3).map(|(name, one)| format!("`{name}` {:.0} %", part(one) * 100.)).collect();
            if let Some((_, first)) = list.first() {
                let sure = if bare > 0.3 { 0.85 } else { 0.62 };
                let flaw = Flaw::new(Topic::Art, "plain shapes", 0.35 + 0.3 * all, sure)
                    .at(first.first.0, Some(first.first.2))
                    .what(format!(
                        "{:.0} % of what is seen are shapes in one color, without a texture: {}",
                        all * 100.,
                        named.join(", ")
                    ))
                    .fix("give the largest ones materials with textures first, then put models in the place of the others")
                    .seek("material wall floor");
                flaws.add(flaw.of(first.first.1.clone()));
            }
        }
        let [pictures, images] = self.flat;
        let [canvases, drawn] = self.canvas;
        if pictures > 0 && images == 0 || pictures == 0 && self.cells == 0. && canvases > 1 && drawn == 0 {
            let flaw = Flaw::new(Topic::Art, "no images", 0.4, 0.5)
                .what("everything is drawn from plain shapes, and no image is used anywhere")
                .fix("if that is not the style of the game, use sprites and tiles")
                .seek("tiles tileset");
            flaws.add(flaw);
        }
    }
}

#[test]
fn a_material_of_a_file_is_no_plain_color() {
    let named = |name: &str| Material { like: Some(name.into()), ..Material::default() };
    assert!(surface(Some(&named("castle"))) == Surface::Made);
    assert!(surface(Some(&Material { roughness: 0.5, ..Material::default() })) == Surface::Plain);
}
