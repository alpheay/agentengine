//! The flat world of sprites, shapes and tiles: from where it is seen, and what somebody can know of a picture of it.
use crate::frame::Flat;
use crate::inspect::{rect, round};
use agentengine_core::{Fault, Rect2, Result, Transform2D, Vec2};
use agentengine_reflect::{Value, json};
use agentengine_sprite::{self as sprite, *};
use agentengine_world::{Entity, Transform, Transform2, World};

/// Whether anything in this world is for the sprite renderer.
pub fn has_plane(world: &World) -> bool {
    world.first::<Sprite>().is_some()
        || world.first::<Shape2>().is_some()
        || world.first::<Tilemap>().is_some()
        || world.first::<Text2>().is_some()
        || world.first::<Camera2>().is_some()
        || world.first::<Light2>().is_some()
        || world.first::<Ambient2>().is_some()
}

/// Whether an entity has its place in the flat world and not in the scene.
pub fn is_flat(world: &World, entity: Entity) -> bool {
    world.has::<Transform2>(entity) && !world.has::<Transform>(entity)
}

/// The same view as a place on the canvas, for what the game draws over it.
pub fn on_canvas(look: &View2, scale: f64) -> Flat {
    let size = Vec2::new(look.size[0] as f32, look.size[1] as f32) / scale;
    Flat::new(look.center, size.y() * scale / f64::from(look.scale), size)
}

/// Everything that a world shows, in its own units.
pub fn extent(world: &World, art: &Art, size: [u32; 2], only: Option<Entity>) -> Option<Rect2> {
    let below = |mut one: Entity, top: Entity| loop {
        if one == top {
            return true;
        }
        match world.parent(one) {
            Some(parent) => one = parent,
            None => return false,
        }
    };
    let look = View2::new(Vec2::ZERO, 100., size);
    let seen = sprite::inspect(&Shot::new(world, art, size).view(look));
    let rects = seen.into_iter().filter(|one| {
        !is_behind(world, one.entity) && one.sight != Sight::Invisible && only.is_none_or(|top| below(one.entity, top))
    });
    let back = look.matrix().affine_inverse();
    rects.map(|one| back * one.rect).filter(|rect| rect.is_finite()).reduce(Rect2::merge)
}

/// Layers of a parallax move with the camera and have no place of their own.
pub(crate) fn is_behind(world: &World, entity: Entity) -> bool {
    std::iter::successors(Some(entity), |one| world.parent(*one)).any(|one| world.has::<Parallax>(one))
}

/// See all of a rectangle.
fn fit(rect: Rect2, size: [u32; 2], least: f32) -> View2 {
    let aspect = size[0] as f32 / size[1].max(1) as f32;
    let height = (rect.size.y * 1.12).max(rect.size.x * 1.12 / aspect).max(least);
    View2::new(rect.get_center(), height, size)
}

/// All of the world.
pub fn whole(world: &World, art: &Art, size: [u32; 2]) -> View2 {
    extent(world, art, size, None).map_or_else(|| View2::new(Vec2::ZERO, 10., size), |all| fit(all, size, 0.01))
}

/// An entity with some of what is around it.
pub fn near(world: &World, art: &Art, size: [u32; 2], entity: Entity) -> View2 {
    let place = global2(world, entity).origin;
    match extent(world, art, size, Some(entity)) {
        Some(own) if own.has_area() => fit(own.grow(f64::from(own.size.x.max(own.size.y))), size, 0.01),
        _ => View2::new(place, 4., size),
    }
}

/// The names of overlays that only a flat world has.
pub const OVERLAYS: [&str; 2] = ["cells", "collision"];

/// Those that the sprite renderer draws by itself, out of all that somebody wants to see.
pub fn overlay(names: &[String]) -> Overlay {
    let has = |name: &str| names.iter().any(|own| own == name);
    Overlay {
        names: has("names"),
        bounds: has("bounds"),
        pivots: has("axes"),
        grid: has("grid"),
        cells: has("cells"),
        collision: has("collision"),
        lights: has("lights"),
    }
}

fn point(v: Vec2) -> Value {
    json!([round(v.x(), 3), round(v.y(), 3)])
}

/// The entities of a picture, the largest first, in the words that a scene has too.
pub fn inspect(shot: &Shot<'_>, out: &mut Value) -> [Vec<Value>; 3] {
    let look = shot.look();
    out["camera"] =
        json!({"center": point(look.center), "height": round(f64::from(look.size[1]) / f64::from(look.scale), 3)});
    let size = look.size;
    let picture = Rect2::new(Vec2::ZERO, Vec2::new(size[0] as f32, size[1] as f32));
    let (mut list, mut hidden, mut outside) = (Vec::new(), Vec::new(), Vec::new());
    for one in sprite::inspect(shot) {
        let end = one.rect.end();
        let own = rect([one.rect.position.x, one.rect.position.y, end.x, end.y], size);
        let mut entry = json!({"entity": one.name, "shows": one.shows, "rect": own, "layer": one.layer});
        match one.sight {
            Sight::Visible | Sight::Partly => {
                let inside = one.rect.intersection(picture).size;
                let share = inside.x() * inside.y() / (picture.size.x() * picture.size.y());
                entry["share"] = json!(round(share * f64::from(one.free), 4));
                if one.free < 0.95 {
                    entry["seen"] = json!(round(one.free.into(), 2));
                    entry["hidden_by"] = json!(one.behind.first());
                }
                list.push((share * f64::from(one.free), entry));
            }
            Sight::Hidden => {
                entry["hidden_by"] = json!(one.behind.first());
                hidden.push(entry);
            }
            Sight::Invisible => {
                entry["invisible"] = true.into();
                hidden.push(entry);
            }
            Sight::Outside => {
                let (from, to) = (one.rect.position, end);
                let place = if to.x <= 0. {
                    "left"
                } else if from.x >= picture.size.x {
                    "right"
                } else if to.y <= 0. {
                    "above"
                } else {
                    "below"
                };
                outside.push(json!({"entity": one.name, "where": place}));
            }
        }
    }
    list.sort_by(|a, b| b.0.total_cmp(&a.0));
    [list.into_iter().map(|(_, entry)| entry).collect(), hidden, outside]
}

/// What lies at a pixel, from front to back.
pub fn pick(shot: &Shot<'_>, at: Vec2) -> Vec<Value> {
    let place = point(shot.look().to_world(at));
    let picked = sprite::pick(shot, at).into_iter().map(|one| {
        let mut entry = json!({"entity": one.name, "shows": one.shows, "at": place});
        if let Some(cell) = one.cell {
            (entry["cell"], entry["tile"]) = (json!(cell), json!(one.tile));
        }
        entry
    });
    picked.collect()
}

/// What a world wants to show and cannot.
pub fn problems(world: &World, art: &Art) -> Vec<Fault> {
    let mut found = sprite::problems(world, art);
    // They are among the others as mere text, and here with their files.
    let mut faults = art.problems();
    found.retain(|one| !faults.iter().any(|fault| *one == fault.to_string()));
    faults.extend(found.into_iter().map(Fault::new));
    faults
}

/// `{"center": [3, 2], "height": 8}`.
pub fn parse(object: &agentengine_reflect::Map<String, Value>) -> Option<Result<(Vec2, f32)>> {
    let center = object.get("center")?;
    let numbers: Option<Vec<f64>> = center.as_array().map(|list| list.iter().filter_map(Value::as_f64).collect());
    let height = object.get("height").map_or(Some(10.), Value::as_f64).filter(|height| *height > 0.);
    Some(match (numbers.as_deref(), height) {
        (Some([x, y]), Some(height)) if object.len() <= 2 => Ok((Vec2::new(*x as f32, *y as f32), height as f32)),
        _ => Err(Fault::new("a view of a flat world is a place and a height")
            .fix(r#"use {"center": [3, 2], "height": 8} in units of the world"#)),
    })
}

/// From the canvas of a small part of the picture, for a game that draws its flat world by itself.
pub fn flat_eye(flat: &Flat, place: Transform2D, size: [u32; 2]) -> agentengine_particles::FlatEye {
    let pixels = Vec2::new(size[0] as f32, size[1] as f32);
    let back = place.affine_inverse();
    let (center, top) = (flat.to_world(back * (pixels * 0.5)), flat.to_world(back * Vec2::new(pixels.x * 0.5, 0.)));
    agentengine_particles::FlatEye { center, height: (top.y - center.y) * 2., degrees: 0., size }
}
