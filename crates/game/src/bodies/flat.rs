//! What the physics of a flat world needs from what is drawn.
use super::Solid;
use crate::library::Library;
use crate::physics::{Collider2, Piece2, Shape2};
use agentengine_core::{Rect2, Vec2};
use agentengine_sprite::{Form, Shape2 as Drawn, Tilemap};
use agentengine_world::World;

/// The same as `fit` in the plane. A collider on a tile map has the shape of all tiles with the tag `solid`, and of its
/// slopes.
pub fn fit2(world: &mut World, library: &Library) {
    let mut drawn = Vec::new();
    for (entity, _) in world.all::<Solid>() {
        let known = world.get::<Collider2>(entity);
        let Some(form) = world.get::<Drawn>(entity).map(|shape| &shape.form) else {
            if known.is_none() && world.has::<Tilemap>(entity) {
                drawn.push((entity, Collider2::default()));
            }
            continue;
        };
        let wanted = match form {
            Form::Rect { size, .. } => Shape2::Box { size: *size },
            Form::Circle { radius } => Shape2::Ball { radius: *radius },
            Form::Capsule { height, radius } => Shape2::Capsule { radius: *radius, height: *height },
            Form::Polygon(points) => {
                // One that is not convex is cut into triangles, which move as one.
                let part = |[a, b, c]: [Vec2; 3]| Piece2 {
                    shape: Shape2::Hull { points: vec![a, b, c] },
                    offset: Vec2::ZERO,
                    degrees: 0.,
                };
                match is_convex(points) {
                    true => Shape2::Hull { points: points.clone() },
                    false => Shape2::Compound { parts: triangulate(points).into_iter().map(part).collect() },
                }
            }
            Form::Line { points, .. } => Shape2::Line { points: points.clone() },
        };
        if known.is_none_or(|known| known.shape != wanted) {
            drawn.push((entity, Collider2 { shape: wanted, ..known.cloned().unwrap_or_default() }));
        }
    }
    for (entity, collider) in drawn {
        world.insert(entity, collider);
    }
    let mut news = Vec::new();
    for (entity, map) in world.all::<Tilemap>() {
        let Some(collider) = world.get::<Collider2>(entity) else { continue };
        let art = library.art();
        let (rects, slopes) = (map.rects(&art, "solid"), map.slopes(&art));
        let part =
            |rect: &Rect2| Piece2 { shape: Shape2::Box { size: rect.size }, offset: rect.get_center(), degrees: 0. };
        let slope = |points: &Vec<Vec2>| Piece2 {
            shape: Shape2::Hull { points: points.clone() },
            offset: Vec2::ZERO,
            degrees: 0.,
        };
        let parts = || rects.iter().map(part).chain(slopes.iter().map(slope));
        let same = match &collider.shape {
            Shape2::Compound { parts: own } => {
                own.len() == rects.len() + slopes.len() && own.iter().zip(parts()).all(|(own, part)| *own == part)
            }
            _ => rects.is_empty() && slopes.is_empty(),
        };
        if !same {
            news.push((entity, Shape2::Compound { parts: parts().collect() }));
        }
    }
    for (entity, shape) in news {
        if let Some(collider) = world.get_mut::<Collider2>(entity) {
            collider.shape = shape;
        }
    }
}

fn bend(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    (b - a).cross(c - b)
}

fn is_convex(points: &[Vec2]) -> bool {
    let n = points.len();
    let turns = (0..n).map(|i| bend(points[i], points[(i + 1) % n], points[(i + 2) % n]));
    let (mut left, mut right) = (false, false);
    turns.for_each(|turn| (left, right) = (left || turn > 0., right || turn < 0.));
    !(left && right)
}

/// Cut off one corner after the other that has nothing else inside.
fn triangulate(points: &[Vec2]) -> Vec<[Vec2; 3]> {
    let mut rest = points.to_vec();
    let area: f64 = (0..rest.len()).map(|i| rest[i].cross(rest[(i + 1) % rest.len()])).sum();
    if area < 0. {
        rest.reverse();
    }
    let mut parts = Vec::new();
    while rest.len() > 3 {
        let n = rest.len();
        let corners = |i: usize| [rest[(i + n - 1) % n], rest[i], rest[(i + 1) % n]];
        let ear = (0..n).find(|i| {
            let [a, b, c] = corners(*i);
            let inside = |p: &&Vec2| bend(a, b, **p) > 0. && bend(b, c, **p) > 0. && bend(c, a, **p) > 0.;
            bend(a, b, c) > 0. && !rest.iter().any(|p| inside(&p))
        });
        // A line that crosses itself has none. Something is better than nothing.
        let ear = ear.unwrap_or(0);
        parts.push(corners(ear));
        rest.remove(ear);
    }
    parts.extend(<[Vec2; 3]>::try_from(rest).ok());
    parts.retain(|[a, b, c]| bend(*a, *b, *c).abs() > 1e-9);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_that_is_not_convex_is_cut_into_triangles() {
        let points = |list: &[[f32; 2]]| list.iter().map(|[x, y]| Vec2::new(*x, *y)).collect::<Vec<_>>();
        let hook = points(&[[0., 0.], [3., 0.], [3., 1.], [1., 1.], [1., 3.], [0., 3.]]);
        assert!(!is_convex(&hook) && is_convex(&hook[..4]));
        for turned in [hook.clone(), hook.into_iter().rev().collect()] {
            let area: f64 = triangulate(&turned).iter().map(|[a, b, c]| bend(*a, *b, *c) / 2.).sum();
            assert!((area - 5.).abs() < 1e-6, "{area}");
        }
    }
}
