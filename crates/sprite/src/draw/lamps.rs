//! Which lamps shine into a picture, and what stops their light.
use super::maps::{changed, with_neighbours};
use crate::camera::View2;
use crate::cells::{Chunk, ChunkPlace, SIDE};
use crate::gather::{By, Lens};
use crate::tilemap::Tagged;
use crate::{Ambient2, Light2, Occluder2, Parallax, Shot, Tilemap};
use agentengine_core::{Color, Rect2, Transform2D, Vec2, jobs};
use agentengine_world::Entity;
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

/// `None` when the world has no lamps at all, so that everything is as bright as its colours.
pub(crate) fn lamps(shot: &Shot<'_>, view: View2, borders: &mut Borders) -> Option<Lit> {
    let world = shot.world;
    let ambient = world.first::<Ambient2>().map(|(_, ambient)| ambient.clone());
    if ambient.is_none() && world.first::<Light2>().is_none() {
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
            shown.push((light, place, center, radius));
        }
    }
    if shown.iter().any(|(light, ..)| light.shadows) {
        borders.update(shot);
    }
    // In the world, so each is only turned into pixels for the lamps near it.
    let solid: Vec<(Vec<Vec2>, Rect2)> = world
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
            Some((points, around))
        })
        .collect();
    let maps: Vec<_> = borders
        .0
        .iter()
        .filter_map(|(entity, border)| {
            let (place, size) = (shot.place(*entity), world.get::<Tilemap>(*entity)?.tile_size);
            let (x, y) = (lens.way(place.x.by(size.x)), lens.way(place.y.by(size.y)));
            let look = Transform2D::new(x, y, lens.point(place.origin));
            (look.determinant() != 0.).then(|| (border, look, look.affine_inverse()))
        })
        .collect();

    // The columns of the shader's map of shadows are the limit, not the number of lamps.
    let most_rows = 4096;
    for (light, place, center, radius) in shown {
        let half = (light.angle * 0.5).to_radians().min(std::f32::consts::PI);
        let way = lens.way(place.x).normalized();
        let mut row = -1.;
        if light.shadows && lit.rows + 2 <= most_rows {
            row = lit.rows as f32;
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
            for (points, around) in &solid {
                if around.grow(1.).intersects(reach) {
                    (0..points.len()).for_each(|i| edge(points[i], points[(i + 1) % points.len()]));
                }
            }
            for (border, look, back) in &maps {
                let cells = *back * reach;
                let chunk = |v: f32| (v.floor() as i32).div_euclid(SIDE);
                let (low, high) = (cells.position, cells.end());
                for cy in chunk(low.y)..=chunk(high.y) {
                    for (_, edges) in border.edges.range((cy, chunk(low.x))..=(cy, chunk(high.x))) {
                        for [a, b] in edges {
                            let point = |p: &[i32; 2]| *look * Vec2::new(p[0] as f32, p[1] as f32);
                            // A map that is mirrored has its solid side on the right.
                            let (a, b) = if look.determinant() > 0. { (b, a) } else { (a, b) };
                            edge(point(a), point(b));
                        }
                    }
                }
            }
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
