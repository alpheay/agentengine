//! Which lamps shine into a picture, and what stops their light.
use super::maps::{changed, with_neighbours};
use crate::camera::View2;
use crate::cells::{Chunk, ChunkPlace, SIDE};
use crate::gather::{By, Lens};
use crate::tilemap::Tagged;
use crate::{Ambient2, Light2, Occluder2, Parallax, Shot, Tilemap, is_lit};
use agentengine_core::{Color, Rect2, Transform2D, Vec2, jobs};
use agentengine_world::{Entity, World};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// As in the shader.
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Lamp {
    center: [f32; 2],
    radius: f32,
    falloff: f32,
    color: [f32; 3],
    height: f32,
    way: [f32; 2],
    outer: f32,
    inner: f32,
    size: f32,
    depth: f32,
    row: f32,
    unused: f32,
}
/// A border of something solid, in pixels from a lamp.
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Edge {
    a: [f32; 2],
    b: [f32; 2],
    row: f32,
    radius: f32,
}

#[derive(Default)]
pub(crate) struct Lit {
    pub ambient: [f32; 4],
    pub lamps: Vec<Lamp>,
    pub edges: Vec<Edge>,
    /// Of the map of shadows, two for each lamp with shadows.
    pub rows: u32,
}

struct Border {
    layers: Vec<BTreeMap<ChunkPlace, Arc<Chunk>>>,
    tag: String,
    pictures: Vec<u32>,
    edges: BTreeMap<ChunkPlace, Vec<[[i32; 2]; 2]>>,
}

/// The borders of tile maps, which rarely change.
#[derive(Default)]
pub(crate) struct Borders(BTreeMap<Entity, Border>);

impl Borders {
    fn update(&mut self, shot: &Shot<'_>) {
        self.0.retain(|entity, _| shot.world.has::<Tilemap>(*entity));
        for (entity, map) in shot.world.all::<Tilemap>() {
            if map.shadow_tag.is_empty() {
                self.0.remove(&entity);
                continue;
            }
            let pictures: Vec<u32> = map.sets.iter().map(|path| shot.art.get(path).id).collect();
            let known = self.0.get(&entity).filter(|border| {
                border.layers.len() == map.layers.len() && border.tag == map.shadow_tag && border.pictures == pictures
            });
            let dirty: BTreeSet<ChunkPlace> = match known {
                Some(border) => {
                    let layers = border.layers.iter().zip(&map.layers);
                    layers.flat_map(|(old, layer)| changed(old, layer.cells.chunks())).collect()
                }
                None => map.layers.iter().flat_map(|layer| layer.cells.chunks().keys().copied()).collect(),
            };
            if known.is_some() && dirty.is_empty() {
                continue;
            }
            let old = known.is_some().then(|| self.0.remove(&entity)).flatten();
            let mut edges = old.map(|border| border.edges).unwrap_or_default();
            let tagged = Tagged::new(map, shot.art, &map.shadow_tag);
            let dirty: Vec<ChunkPlace> = with_neighbours(&dirty).into_iter().collect();
            for (place, border) in dirty.iter().zip(jobs::map(&dirty, |place| tagged.border(*place))) {
                if border.is_empty() {
                    edges.remove(place)
                } else {
                    edges.insert(*place, border)
                };
            }
            let layers = map.layers.iter().map(|layer| layer.cells.chunks().clone()).collect();
            self.0.insert(entity, Border { layers, tag: map.shadow_tag.clone(), pictures, edges });
        }
    }
}

fn linear(color: Color, energy: f32) -> [f32; 3] {
    [color.r, color.g, color.b].map(|c| c.max(0.).powf(2.2) * energy.max(0.))
}

/// What stops the light in this picture, in pixels.
struct Walls<'a> {
    /// Every `occluder2` with the rectangle around it.
    solid: Vec<(Entity, Vec<Vec2>, Rect2)>,
    /// Every map with what turns its cells into pixels, and back.
    maps: Vec<(Entity, &'a Border, Transform2D, Transform2D)>,
}

/// So far before a wall a lamp shines at least, in units.
const BEFORE: f64 = 0.04;

impl Walls<'_> {
    /// Every border that comes near this rectangle, from one end to the other. In the picture its solid side is on the
    /// right. Without those of `but` and all that belongs to it.
    fn visit(&self, reach: Rect2, but: Option<(&World, Entity)>, edge: &mut dyn FnMut(Vec2, Vec2)) {
        for (entity, points, around) in &self.solid {
            let is_own = || but.is_some_and(|(world, own)| root(world, *entity) == own);
            if around.grow(1.).intersects(reach) && !is_own() {
                (0..points.len()).for_each(|i| edge(points[i], points[(i + 1) % points.len()]));
            }
        }
        for (_, border, look, back) in &self.maps {
            let cells = *back * reach;
            let chunk = |v: f32| (v.floor() as i32).div_euclid(SIDE);
            let (low, high) = (cells.position, cells.end());
            let columns = chunk(low.x)..=chunk(high.x);
            let rows = border.edges.range((chunk(low.y), i32::MIN)..=(chunk(high.y), i32::MAX));
            for [a, b] in rows.filter(|((_, cx), _)| columns.contains(cx)).flat_map(|(_, edges)| edges) {
                let point = |p: &[i32; 2]| *look * Vec2::new(p[0] as f32, p[1] as f32);
                // A map that is mirrored has its solid side on the right.
                let (a, b) = if look.determinant() > 0. { (b, a) } else { (a, b) };
                edge(point(a), point(b));
            }
        }
    }

    /// Whether this pixel is within a wall that does not belong to `own`.
    fn hold(&self, shot: &Shot<'_>, own: Entity, at: Vec2) -> bool {
        let within = |points: &[Vec2]| {
            let crossed = (0..points.len()).filter(|i| {
                let (a, b) = (points[*i], points[(i + 1) % points.len()]);
                (a.y > at.y) != (b.y > at.y) && at.x < a.x + (b.x - a.x) * ((at.y - a.y) / (b.y - a.y))
            });
            crossed.count() % 2 == 1
        };
        let of_others = |entity: Entity| root(shot.world, entity) != own;
        self.solid.iter().any(|(entity, points, _)| within(points) && of_others(*entity))
            || self.maps.iter().any(|(entity, _, _, back)| {
                let (cell, map) = (*back * at, shot.world.get::<Tilemap>(*entity));
                let cell = [cell.x.floor() as i32, cell.y.floor() as i32];
                map.is_some_and(|map| map.is_tagged(shot.art, cell, &map.shadow_tag))
            })
    }

    /// Where a lamp shines from. Within a wall it would make the wall glow from inside and leave the room dark: the
    /// lantern before somebody who stands against a step. So it shines from the surface, on the side of the one who
    /// carries it. A lamp that stands free is where it is, and one deep in a wall too: whoever built that wants a glow.
    fn before(&self, shot: &Shot<'_>, lens: &Lens, lamp: Entity, center: Vec2, unit: f64) -> Vec2 {
        let own = root(shot.world, lamp);
        let mut near = Vec::new();
        let reach = Rect2::new(center, Vec2::ZERO).grow(unit * 1.5);
        self.visit(reach, Some((shot.world, own)), &mut |a, b| near.push((a, b)));
        let closest = |(a, b): &(Vec2, Vec2)| {
            let line = *b - *a;
            let along = ((center - *a).dot(line) / line.length_squared().max(1e-9)).clamp(0., 1.);
            *a + line * along
        };
        let far = |point: Vec2| (point - center).length();
        let nearest = near.iter().map(|edge| (closest(edge), *edge)).min_by(|a, b| far(a.0).total_cmp(&far(b.0)));
        let Some(mut found) = nearest else { return center };
        let inside = self.hold(shot, own, center);
        if !inside && far(found.0) >= unit * BEFORE || inside && far(found.0) > unit {
            return center;
        }
        let bearer = lens.point(shot.place(own).origin);
        if inside && own != lamp && far(bearer) < unit * 1.5 {
            // Back to the one who carries it, until it is out.
            let way = bearer - center;
            let crossing = |(a, b): &(Vec2, Vec2)| {
                let (line, off) = (*b - *a, *a - center);
                let across = way.cross(line);
                let (along, on) = (off.cross(line) / across, off.cross(way) / across);
                let meets = across != 0. && (0. ..=1.).contains(&along) && (0. ..=1.).contains(&on);
                meets.then(|| (center + way * along, (*a, *b)))
            };
            let out = near.iter().filter_map(crossing).min_by(|a, b| far(a.0).total_cmp(&far(b.0)));
            found = out.unwrap_or(found);
        }
        let (point, (a, b)) = found;
        let free = Vec2::new(-(b - a).y, (b - a).x).normalized();
        let moved = point + free * (unit * BEFORE);
        if self.hold(shot, own, moved) { center } else { moved }
    }
}

/// The one at the top, to whom all of it belongs.
fn root(world: &World, entity: Entity) -> Entity {
    let mut own = entity;
    while let Some(parent) = world.parent(own) {
        own = parent;
    }
    own
}

/// `None` when the world has no lamps at all, so that everything is as bright as its colours.
pub(crate) fn lamps(shot: &Shot<'_>, view: View2, borders: &mut Borders) -> Option<Lit> {
    let world = shot.world;
    let ambient = world.first::<Ambient2>().map(|(_, ambient)| ambient.clone());
    if !is_lit(world) {
        return None;
    }
    let ambient = ambient.unwrap_or_default();
    let [r, g, b] = linear(ambient.color, ambient.energy);
    let mut lit = Lit { ambient: [r, g, b, 1.], ..Lit::default() };

    let lens = Lens::new(view);
    let picture = Rect2::new(Vec2::ZERO, Vec2::new(view.size[0] as f32, view.size[1] as f32));
    let mut shown = Vec::new();
    for (entity, light) in world.all::<Light2>() {
        let mut place = shot.place(entity);
        if let Some(far) = world.get::<Parallax>(entity) {
            place.origin += lens.view.center * (Vec2::ONE - far.factor) + far.drift * shot.time;
        }
        let center = lens.point(place.origin);
        let radius = light.radius * view.scale * place.x.length() as f32;
        let nearest = center.max(picture.position).min(picture.end());
        let reaches = (nearest - center).length() < f64::from(radius);
        if light.visible && light.energy > 0. && radius > 0. && light.angle > 0. && reaches {
            shown.push((entity, light, place, center, radius));
        }
    }
    if shown.iter().any(|(_, light, ..)| light.shadows) {
        borders.update(shot);
    }
    // In the world, so each is only turned into pixels for the lamps near it.
    let solid = world
        .all::<Occluder2>()
        .filter_map(|(entity, occluder)| {
            let place = shot.place(entity);
            let mut points: Vec<Vec2> =
                occluder.form.corners().into_iter().map(|point| lens.point(place * point)).collect();
            if place.determinant() < 0. {
                points.reverse();
            }
            let first = Rect2::new(*points.first()?, Vec2::ZERO);
            let around = points.iter().fold(first, |rect, point| rect.expand(*point));
            Some((entity, points, around))
        })
        .collect();
    let maps = borders
        .0
        .iter()
        .filter_map(|(entity, border)| {
            let (place, size) = (shot.place(*entity), world.get::<Tilemap>(*entity)?.tile_size);
            let (x, y) = (lens.way(place.x.by(size.x)), lens.way(place.y.by(size.y)));
            let look = Transform2D::new(x, y, lens.point(place.origin));
            (look.determinant() != 0.).then(|| (*entity, border, look, look.affine_inverse()))
        })
        .collect();
    let walls = Walls { solid, maps };

    // The columns of the shader's map of shadows are the limit, not the number of lamps.
    let most_rows = 4096;
    for (entity, light, place, mut center, radius) in shown {
        let half = (light.angle * 0.5).to_radians().min(std::f32::consts::PI);
        let way = lens.way(place.x).normalized();
        let mut row = -1.;
        if light.shadows && lit.rows + 2 <= most_rows {
            row = lit.rows as f32;
            center = walls.before(shot, &lens, entity, center, f64::from(view.scale));
            let before = lit.edges.len();
            let mut edge = |a: Vec2, b: Vec2| {
                let (a, b) = (a - center, b - center);
                let line = b - a;
                let along = (-a.dot(line) / line.length_squared().max(1e-9)).clamp(0., 1.);
                if (a + line * along).length() >= f64::from(radius) {
                    return;
                }
                // Solid is on the left when looking from a to b with Y up. So a lamp on the right sees the
                // front of this edge. In the picture Y goes down, which turns the sign around.
                let front = a.cross(b) > 0.;
                let row = row + if front { 0. } else { 1. };
                lit.edges.push(Edge { a: [a.x, a.y], b: [b.x, b.y], row, radius });
            };
            let reach = Rect2::new(center - Vec2::splat(radius), Vec2::splat(radius * 2.));
            walls.visit(reach, None, &mut edge);
            if lit.edges.len() == before {
                row = -1.;
            } else {
                lit.rows += 2;
            }
        }
        let scale = radius / light.radius;
        lit.lamps.push(Lamp {
            center: [center.x, center.y],
            radius,
            falloff: light.falloff.max(0.01),
            color: linear(light.color, light.energy),
            height: light.height * scale,
            way: [way.x, way.y],
            outer: if light.angle >= 360. { 4. } else { half },
            inner: half * (1. - light.softness.clamp(0.02, 1.)),
            size: light.size * scale,
            depth: light.depth * scale,
            row,
            unused: 0.,
        });
    }
    Some(lit)
}
