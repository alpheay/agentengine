//! What the place does to a sound: the rooms with their echo, and the walls in between.
//!
//! All of it is asked anew for a moment and changes nothing. The loudspeaker makes the way from one moment to the next
//! smooth, and `inspect` tells the moment itself.
use super::ear::Ear;
use super::parts::{Echo, Hearing, Room, Surface};
use crate::game::Place;
use agentengine_audio::Reverb;
use agentengine_core::{Transform3D, Vec3};
use agentengine_reflect::{Reflect, Wall};
use agentengine_world::{Entity, Transform, Transform2, World};
use std::cell::Cell;

/// What stands between two places, from whatever physics the game has.
pub type Walls<'a> = &'a dyn Fn(Vec3, Vec3, bool) -> Option<Wall>;

/// The physics can be any part of the state, or a part of one.
pub fn wall_in(game: &dyn Reflect, from: Vec3, to: Vec3, flat: bool) -> Option<Wall> {
    let mut found: Option<Wall> = None;
    let mut ask = |item: &dyn Reflect| {
        let wall = item.wall_between(from, to, flat);
        found = match (found, wall) {
            (Some(a), Some(b)) if a.parts() != b.parts() => Some(if a.parts() { a } else { b }),
            (Some(a), Some(b)) => Some(Wall { far: a.far.min(b.far), ..if a.near <= b.near { a } else { b } }),
            (a, b) => a.or(b),
        };
    };
    game.each_part(&mut |part| {
        ask(part.item);
        part.item.each_part(&mut |part| ask(part.item));
    });
    found
}

impl Echo {
    fn reverb(self) -> Reverb {
        match self {
            Self::SmallRoom => Reverb::SMALL_ROOM,
            Self::Hall => Reverb::HALL,
            Self::Cave => Reverb::CAVE,
            Self::Cathedral => Reverb::CATHEDRAL,
            Self::Forest => Reverb::FOREST,
            Self::Street => Reverb::STREET,
            Self::MetalCorridor => Reverb::METAL_CORRIDOR,
            Self::Underwater => Reverb::UNDERWATER,
        }
    }
    /// How much the place takes from the sounds themselves, as a wall would.
    fn dull(self) -> f32 {
        if self == Self::Underwater { 0.6 } else { 0. }
    }
}

/// Somebody who hears, in a world.
#[derive(Clone, Copy)]
pub struct Around<'a> {
    pub world: Option<&'a World>,
    pub ear: Ear,
    pub walls: Walls<'a>,
    /// Of the game, for scenes that say nothing.
    pub usual: Option<Hearing>,
}

/// Whose echo it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Room(Entity),
    /// The distances to the walls, for the so-manieth time.
    Measured(u32),
}

/// One room that is heard, and how much the ear is in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Answer {
    pub whose: Whose,
    pub part: f32,
    pub reverb: Reverb,
    pub level: f32,
    pub dull: f32,
}

/// What the rays have found around the ear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    /// Width, height and depth in metres.
    pub size: [f32; 3],
    /// How much of it is open sky, 0 to 1.
    pub open: f32,
    /// How long it sounds compared to plaster. Stone sounds longer than cloth.
    hard: f32,
}

/// A room with everything that has to be known to find out who is in it.
pub struct Box3 {
    entity: Entity,
    inverse: Transform3D,
    /// Half of the size, or nothing for the whole scene.
    half: Option<Vec3>,
    edge: f32,
    volume: f32,
    answer: Answer,
}

/// A place that a sound has, as a point of space.
fn point(place: Place) -> Option<(Vec3, bool)> {
    match place {
        Place::Everywhere => None,
        Place::At(at) => Some((at, false)),
        Place::Flat(at) => Some((Vec3::new(at.x, at.y, 0.), true)),
    }
}

/// How large a metre is, if nobody has said it. A flat world in pixels is hundreds of them high.
fn metre(ear: &Ear) -> f32 {
    match ear {
        Ear::Flat { height, .. } if *height > 100. => height / 12.,
        _ => 1.,
    }
}

impl<'a> Around<'a> {
    pub fn metre(&self) -> f32 {
        metre(&self.ear)
    }
    /// What the scene says about hearing, or the game. `None` for one where nobody has asked for it.
    pub fn hearing(&self) -> Option<Hearing> {
        let own = self.world.and_then(|world| world.first::<Hearing>()).map(|(_, hearing)| *hearing);
        own.or(self.usual)
    }
    /// Whether the place matters at all.
    pub fn matters(&self) -> bool {
        self.ear != Ear::Nowhere
            && (self.hearing().is_some() || self.world.is_some_and(|world| world.first::<Room>().is_some()))
    }

    /// Where the walls and rooms are seen from, and whether that is in a flat world.
    pub fn head(&self) -> Option<(Vec3, bool)> {
        let (camera, flat) = match self.ear {
            Ear::Nowhere => return None,
            Ear::Space(place) => (place.origin, false),
            Ear::Flat { center, .. } => (Vec3::new(center.x, center.y, 0.), true),
        };
        let own = self.hearing().and_then(|hearing| hearing.ear).zip(self.world);
        let own = own.filter(|(entity, world)| world.contains(*entity)).and_then(|(entity, world)| {
            let (at, is_flat) = point(super::now::place_of(world, entity))?;
            (is_flat == flat).then(|| at + stands(world, entity))
        });
        Some((own.unwrap_or(camera), flat))
    }

    /// All rooms, the smallest first.
    pub fn rooms(&self) -> Vec<Box3> {
        let (Some(world), Some((_, flat))) = (self.world, self.head()) else { return Vec::new() };
        let mut all: Vec<Box3> = Vec::new();
        for (entity, room) in world.all::<Room>() {
            // One with a place belongs to that kind of world, and one without to both.
            let is_flat = world.has::<Transform2>(entity);
            if room.size.is_some() && (is_flat || world.has::<Transform>(entity)) && is_flat != flat {
                continue;
            }
            let place = if is_flat { in_space(world, entity) } else { world.global(entity) };
            let mut reverb = room.kind.reverb();
            let mut volume = f32::INFINITY;
            if let Some(size) = room.size {
                let grown = [place.basis.x(), place.basis.y(), place.basis.z()].map(|axis| axis.length() as f32);
                let metre = if flat { metre(&self.ear) } else { 1. };
                let mut own = [size.x * grown[0], size.y * grown[1], size.z * grown[2]].map(|side| side.abs() / metre);
                if flat {
                    // As deep as it is wide or high, whichever is less.
                    own[2] = own[0].min(own[1]);
                }
                volume = own.iter().product();
                reverb = reverb.sized(own);
            }
            if let Some(seconds) = room.decay {
                reverb = reverb.lasting(seconds.clamp(0.1, 20.));
            }
            let whose = Whose::Room(entity);
            let answer = Answer { whose, part: 0., reverb, level: room.level.clamp(0., 4.), dull: room.kind.dull() };
            let half = room.size.map(|size| size * 0.5);
            all.push(Box3 { entity, inverse: place.affine_inverse(), half, edge: room.edge.max(0.), volume, answer });
        }
        all.sort_by(|a, b| a.volume.total_cmp(&b.volume).then(a.entity.cmp(&b.entity)));
        all
    }

    /// How much a place is in each of the rooms, all together at most 1.
    pub fn parts(&self, rooms: &[Box3], at: Vec3) -> Vec<(usize, f32)> {
        let flat = matches!(self.ear, Ear::Flat { .. });
        let mut left = 1.;
        let mut found = Vec::new();
        for (index, room) in rooms.iter().enumerate() {
            let part = room.holds(at, flat) * left;
            if part > 0.001 {
                left -= part;
                found.push((index, part));
            }
        }
        found
    }

    /// The echoes at the ear, the strongest first. What the rays have measured fills up where no room is.
    pub fn answers(&self, rooms: &[Box3], measured: Option<(u32, Measured)>) -> Vec<Answer> {
        let Some((head, _)) = self.head() else { return Vec::new() };
        let parts = self.parts(rooms, head);
        let left = 1. - parts.iter().map(|(_, part)| part).sum::<f32>();
        let mut all: Vec<Answer> = parts.into_iter().map(|(i, part)| Answer { part, ..rooms[i].answer }).collect();
        if let Some((number, measured)) = measured.filter(|_| left > 0.01) {
            all.extend(measured.answer(number).map(|answer| Answer { part: left, ..answer }));
        }
        all.sort_by(|a, b| b.part.total_cmp(&a.part));
        all
    }

    /// How much stands between the ear and a sound: 0 is nothing, 1 a thick wall. `spent` counts the rays.
    pub fn wall(&self, place: Place, spent: &Cell<u32>) -> f32 {
        let (Some((head, flat)), Some((at, is_flat))) = (self.head(), point(place)) else { return 0. };
        if flat != is_flat {
            return 0.;
        }
        let ask = |from: Vec3, to: Vec3| {
            spent.set(spent.get() + 1);
            (self.walls)(from, to, flat)
        };
        between(&ask, head, at, flat)
    }

    /// The size of the place from the distances to its walls. `None` outside.
    pub fn measure(&self, spent: &Cell<u32>) -> Option<Measured> {
        let (head, flat) = self.head()?;
        let unit = metre(&self.ear);
        let ask = |way: Vec3, reach: f32| {
            spent.set(spent.get() + 1);
            (self.walls)(head, head + way * f64::from(reach * unit), flat)
        };
        // Across, around and up. In a flat world around is up and down too.
        let around = |i: usize| {
            let turn = i as f32 * std::f32::consts::FRAC_PI_4;
            if flat { Vec3::new(turn.cos(), turn.sin(), 0.) } else { Vec3::new(turn.cos(), 0., turn.sin()) }
        };
        const FAR: f32 = 60.;
        let mut hard = (0., 0);
        let mut missed = 0.;
        let mut far = |way: Vec3| match ask(way, FAR) {
            Some(wall) if wall.near > 0. => {
                hard = (hard.0 + self.hardness(wall.entity), hard.1 + 1);
                wall.near / wall.unit
            }
            _ => {
                missed += 1.;
                FAR
            }
        };
        let ways: [f32; 8] = std::array::from_fn(|i| far(around(i)));
        let mut spans: [f32; 4] = std::array::from_fn(|i| ways[i] + ways[i + 4]);
        let (mut height, mut asked) = (spans[2], 8.);
        if !flat {
            let up = [Vec3::UP, Vec3::new(0.6, 0.8, 0.), Vec3::new(-0.6, 0.8, 0.), Vec3::new(0., 0.8, 0.6)];
            let up = up.map(&mut far);
            // The ground is always there and says nothing about a roof.
            height = up[0] + ask(Vec3::DOWN, FAR).map_or(2., |wall| wall.near / wall.unit);
            asked += 4.;
        }
        let open = missed / asked;
        // Straight across is the shortest way.
        let narrow = (0..4).min_by(|a, b| spans[*a].total_cmp(&spans[*b])).unwrap_or(0);
        let (width, mut depth) = (spans[narrow], spans[(narrow + 2) % 4]);
        if flat {
            spans.sort_by(f32::total_cmp);
            depth = width;
        }
        let hard = if hard.1 == 0 { 1. } else { hard.0 / hard.1 as f32 };
        (open < 0.5).then_some(Measured { size: [width, height, depth], open, hard })
    }

    /// How long a wall lets a room sound, compared to plaster.
    fn hardness(&self, entity: u64) -> f32 {
        let of = self.world.and_then(|world| surface_of(world, Entity::from_bits(entity)));
        match of {
            Some("stone" | "rock" | "brick" | "concrete" | "marble" | "tile" | "tiles" | "ice") => 1.4,
            Some("metal" | "steel" | "iron" | "glass") => 1.6,
            Some("carpet" | "cloth" | "snow" | "grass" | "hay" | "leaves" | "sand") => 0.45,
            Some("wood" | "earth" | "dirt") => 0.85,
            _ => 1.,
        }
    }
}

/// The place of an entity of a flat world in space.
fn in_space(world: &World, entity: Entity) -> Transform3D {
    let mut place = Transform3D::IDENTITY;
    let mut above = Some(entity);
    while let Some(one) = above {
        if let Some(own) = world.get::<Transform2>(one) {
            let own = own.matrix();
            let mut lifted = Transform3D::IDENTITY;
            lifted.basis = agentengine_core::Basis::from_columns(
                Vec3::new(own.x.x, own.x.y, 0.),
                Vec3::new(own.y.x, own.y.y, 0.),
                Vec3::new(0., 0., 1.),
            );
            lifted.origin = Vec3::new(own.origin.x, own.origin.y, 0.);
            place = lifted * place;
        }
        above = world.parent(one);
    }
    place
}

/// Characters have their place at their feet, and hear with their head.
#[allow(unused_variables)]
fn stands(world: &World, entity: Entity) -> Vec3 {
    #[cfg(feature = "physics")]
    if let Some(character) = world.get::<agentengine_physics::Character>(entity) {
        return character.up * 1.6;
    }
    Vec3::ZERO
}

/// What an entity is made of, or the one that it belongs to.
pub fn surface_of(world: &World, entity: Entity) -> Option<&str> {
    let mut above = Some(entity).filter(|entity| world.contains(*entity));
    while let Some(one) = above {
        if let Some(Surface(name)) = world.get::<Surface>(one).filter(|surface| !surface.0.is_empty()) {
            return Some(name);
        }
        above = world.parent(one);
    }
    None
}

impl Box3 {
    pub fn answer(&self, part: f32) -> Answer {
        Answer { part, ..self.answer }
    }
    /// 0 outside, 1 inside, and smooth over the edge.
    fn holds(&self, at: Vec3, flat: bool) -> f32 {
        let Some(half) = self.half else { return 1. };
        let own = self.inverse * at;
        // How far it is to the nearest side, in the units of the world, and below 0 outside.
        let grown = self.inverse.basis.rows;
        let sides = [(own.x, half.x, 0), (own.y, half.y, 1), (own.z, half.z, 2)];
        let depth = sides.iter().take(if flat { 2 } else { 3 }).map(|(at, half, axis)| {
            let scale = (grown[*axis].length() as f32).max(1e-6);
            (half.abs() - at.abs()) / scale
        });
        let depth = depth.fold(f32::INFINITY, f32::min);
        if self.edge < 1e-3 {
            return f32::from(u8::from(depth >= 0.));
        }
        let t = (depth / self.edge + 0.5).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }
}

impl Measured {
    /// `None` for a place that is as good as outside.
    pub fn answer(&self, number: u32) -> Option<Answer> {
        let closed = 1. - self.open / 0.5;
        // Between a chamber and a hall lies everything else.
        let base = if self.size.iter().copied().fold(0., f32::max) < 9. { Reverb::SMALL_ROOM } else { Reverb::HALL };
        let reverb = base.sized(self.size);
        let reverb = reverb.lasting((reverb.decay[1] * self.hard).clamp(0.15, 8.));
        let level = 0.8 * closed * self.hard.sqrt();
        (level > 0.05).then_some(Answer { whose: Whose::Measured(number), part: 1., reverb, level, dull: 0. })
    }
    /// Whether nobody would hear the difference.
    pub fn is_like(&self, other: &Self) -> bool {
        let alike = |a: f32, b: f32| (a / b.max(0.1) - 1.).abs() < 0.3;
        self.size.iter().zip(other.size).all(|(a, b)| alike(*a, b))
            && (self.open - other.open).abs() < 0.15
            && alike(self.hard, other.hard)
    }
}

/// How far beside a wall a door is looked for, in metres, and how far above for the top of a fence.
const ASIDE: [f64; 9] = [0.5, 1., 1.6, 2.3, 3.1, 4., 5., 6.2, 7.5];
const ABOVE: [f64; 5] = [0.7, 1.4, 2.2, 3.2, 4.5];

fn between(ask: &dyn Fn(Vec3, Vec3) -> Option<Wall>, ear: Vec3, sound: Vec3, flat: bool) -> f32 {
    let Some(wall) = ask(ear, sound).filter(Wall::parts) else { return 0. };
    let way = sound - ear;
    let length = way.length() as f32;
    let ahead = way * (1. / f64::from(length.max(1e-6)));
    let unit = wall.unit.max(1e-6);
    let thick = ((length - wall.near - wall.far) / unit).max(0.);
    let solid = 0.6 + 0.4 * (thick / 0.6).min(1.);
    let side = if flat { Vec3::new(-ahead.y, ahead.x, 0.) } else { ahead.cross(Vec3::UP) };
    let side = if side.length() < 1e-3 { Vec3::RIGHT } else { side.normalized() };
    let mut ways: Vec<Vec3> = ASIDE.iter().flat_map(|far| [side * *far, side * -*far]).collect();
    if !flat {
        ways.extend(ABOVE.map(|far| Vec3::UP * far));
    }
    ways.sort_by(|a, b| a.length().total_cmp(&b.length()));
    // Just before the wall and just behind it, and none of them in something. The ear and the sound may be.
    let (before, behind) = (wall.near - 0.2 * unit, length - wall.far + 0.2 * unit);
    let [before, behind] = [before.max(0.), behind.min(length)].map(|far| ear + ahead * f64::from(far));
    for aside in ways {
        let aside = aside * f64::from(unit);
        let (into, out) = (before + aside, behind + aside);
        let open = ask(ear, into).is_none_or(|own| own.near <= 0. && own.far > 0.)
            && ask(into, out).is_none()
            && ask(out, sound).is_none_or(|own| own.far <= 0. && own.near > 0.);
        if open {
            // Sound bends around an edge, the low tones better than the high ones.
            let bend = (out - ear).normalized().dot((sound - into).normalized()) as f32;
            return (0.08 + 0.3 * (1. - bend)).min(solid);
        }
    }
    solid
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall in the plane x = 0, `thick` metres thick, with a hole from `z` = `door[0]` to `door[1]`.
    fn wall(thick: f32, door: [f32; 2]) -> impl Fn(Vec3, Vec3, bool) -> Option<Wall> {
        move |from, to, _| {
            let half = thick * 0.5;
            if (from.x < -half) == (to.x < -half) && (from.x > half) == (to.x > half) {
                return None;
            }
            let way = to - from;
            let length = way.length() as f32;
            let sides = [-half, half].map(|x| ((x - from.x) / way.x).clamp(0., 1.));
            let open = |t: f32| (door[0]..door[1]).contains(&(from.z + way.z * t));
            let [near, far] = [sides[0].min(sides[1]), sides[0].max(sides[1])];
            (!open(near) || !open(far)).then_some(Wall {
                entity: 0,
                near: near * length,
                far: (1. - far) * length,
                unit: 1.,
            })
        }
    }
    fn muffled(walls: Walls, z: f32) -> f32 {
        between(&|from, to| walls(from, to, false), Vec3::new(-4., 1., z), Vec3::new(4., 1., z), false)
    }

    #[test]
    fn a_door_lets_sound_through_and_a_thick_wall_does_not() {
        let whole = wall(0.6, [100., 101.]);
        assert_eq!(muffled(&whole, 0.), 1.);
        assert!((0.6..0.8).contains(&muffled(&wall(0.1, [100., 101.]), 0.)));
        let door = wall(0.6, [-0.6, 0.6]);
        assert_eq!(muffled(&door, 0.), 0.);
        let all: Vec<f32> = [1.5, 3., 5.].iter().map(|z| muffled(&door, *z)).collect();
        assert!(all.windows(2).all(|pair| pair[0] < pair[1]) && all[0] < 0.3 && all[2] < 0.7, "{all:?}");
        assert_eq!(muffled(&door, 12.), 1.);
    }

    #[test]
    fn the_size_of_a_room_comes_from_its_walls() {
        // A box of 8 by 3 by 12 metres around the middle. Outside of it there is nothing.
        let room = |from: Vec3, to: Vec3, _: bool| {
            let (way, half) = (to - from, Vec3::new(4., 1.5, 6.));
            let out = [(from.x, way.x, half.x), (from.y, way.y, half.y), (from.z, way.z, half.z)];
            let near = out.iter().filter(|(_, way, _)| way.abs() > 1e-4);
            let near = near.map(|(at, way, half)| (half * way.signum() - at) / way).fold(f32::INFINITY, f32::min);
            (near < 1.).then(|| Wall { entity: 0, near: near * way.length() as f32, far: 0., unit: 1. })
        };
        let ear = Ear::Space(Transform3D { origin: Vec3::new(1., 0.2, -2.), ..Transform3D::IDENTITY });
        let spent = Cell::new(0);
        let around = Around { world: None, ear, walls: &room, usual: Some(Hearing::default()) };
        let found = around.measure(&spent).unwrap();
        assert!(spent.get() < 16 && found.open == 0.);
        for (side, wanted) in found.size.iter().zip([8., 3., 12.]) {
            assert!((side - wanted).abs() < 0.01, "{found:?}");
        }
        let outside = Around { walls: &|_, _, _| None, ..around };
        assert_eq!(outside.measure(&spent), None);
        let small = found.answer(0).unwrap().reverb;
        let large = Measured { size: [30., 14., 40.], ..found }.answer(0).unwrap().reverb;
        assert!(small.decay[1] < 1.2 && large.decay[1] > small.decay[1] * 1.5, "{small:?} {large:?}");
    }
}
