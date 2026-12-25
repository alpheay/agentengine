//! The land of a world: which terrains there are, how high they are somewhere, and what grows on them.
use crate::field::{Field, Placed, Spot, problem};
use crate::plants::Block;
use crate::scatter::{
    Clearing, Floor, Grass, Limits, MOST_THINGS, Rules, Scatter, Thing, Zone, cover, expected, places,
};
use crate::shape::Picture;
use crate::terrain::{Stamp, Terrain};
use agentengine_core::math::real;
use agentengine_core::{Fault, Transform3D, Vec2, Vec3};
use agentengine_reflect::{Component, Reflect, StateHash, closest};
use agentengine_world::{Entity, Transform, World};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// What the land needs from the rest of a game.
pub trait Around {
    /// The heights of a picture below `assets`, and a number that changes with them.
    fn picture(&self, file: &str) -> Option<(Arc<Picture>, u64)>;
    /// The level top of an entity that is not a terrain: its size along x and z, and how high it is.
    fn top(&self, world: &World, entity: Entity) -> Option<(Vec2, f32)>;
}

/// One terrain in the world.
#[derive(Clone, Debug)]
pub struct Ground {
    pub entity: Entity,
    pub place: Transform3D,
    pub field: Arc<Field>,
    /// Another number is another land.
    pub hash: u64,
    pub solid: bool,
    back: Transform3D,
}

/// The ground at some place of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    pub entity: Entity,
    pub at: Vec3,
    pub normal: Vec3,
    /// How much of the colors `path`, `shore`, `cliff` and `peak` was painted there, from 0 to 1.
    pub paint: [f32; 4],
}

impl Standing {
    /// 0 is level, 90 is a wall.
    pub fn slope(&self) -> f32 {
        real::acosf(self.normal.y).to_degrees()
    }
}

/// All terrains of a world.
#[derive(Clone, Debug, Default)]
pub struct Grounds(pub Vec<Ground>);

impl Grounds {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// The ground above or below a place. Of several the highest. `None` beside all land.
    pub fn at(&self, at: Vec3) -> Option<Standing> {
        let mut best: Option<Standing> = None;
        for ground in &self.0 {
            let within = ground.back * at;
            let Some(Spot { height, normal, paint }) = ground.field.spot(within.x.into(), within.z.into()) else {
                continue;
            };
            let there = ground.place * Vec3::new(within.x, height, within.z);
            if best.is_none_or(|best| best.at.y < there.y) {
                let normal = ground.back.basis.transposed() * normal;
                best = Some(Standing { entity: ground.entity, at: there, normal: normal.normalized(), paint });
            }
        }
        best
    }
    pub fn of(&self, entity: Entity) -> Option<&Ground> {
        self.0.iter().find(|ground| ground.entity == entity)
    }
}

/// What a scatter or a meadow has grown.
#[derive(Clone, Debug)]
pub struct Grown<T> {
    /// Of the ground that it stands on.
    pub place: Transform3D,
    pub ground: Option<Arc<Field>>,
    pub size: Vec2,
    pub hash: u64,
    pub what: Arc<T>,
}

/// Bytes in rows from north to south, one for about each square metre.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cover {
    pub columns: u32,
    pub bytes: Vec<u8>,
}

/// Each with what it was made from, when somebody has last used it, and the land once it is there.
type List<T> = Vec<(u64, u64, Arc<OnceLock<Arc<T>>>)>;
struct Kept<T>(Arc<Mutex<List<T>>>);
impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}
impl<T> Clone for Kept<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<T> Kept<T> {
    /// Land that nobody has used for some time goes, but a few last ones stay for whoever undoes a change.
    fn get(&self, now: u64, hash: u64, make: impl FnOnce() -> T) -> Arc<T> {
        let place = {
            let mut list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((_, used, known)) = list.iter_mut().find(|one| one.0 == hash) {
                *used = now;
                known.clone()
            } else {
                let place = Arc::<OnceLock<Arc<T>>>::default();
                list.push((hash, now, place.clone()));
                while list.iter().filter(|one| one.1 + 8 < now).count() > 8 {
                    let oldest = (0..list.len()).min_by_key(|i| list[*i].1).unwrap_or(0);
                    list.remove(oldest);
                }
                place
            }
        };
        // Whoever wants the same meanwhile waits for it.
        place.get_or_init(|| Arc::new(make())).clone()
    }
}

/// Remembers land that was made, because it takes some time and always comes out the same. A clone remembers the same,
/// also on another thread.
#[derive(Clone, Default)]
pub struct Store {
    now: Arc<AtomicU64>,
    bases: Kept<Field>,
    fields: Kept<Field>,
    things: Kept<Vec<Thing>>,
    covers: Kept<Cover>,
}

fn part_of(item: &dyn Reflect, more: &[u64]) -> u64 {
    let mut hash = StateHash::new();
    item.hash_state(&mut hash);
    more.iter().for_each(|word| hash.word(*word));
    hash.finish()
}

impl Store {
    /// The terrains as they are now, with all stamps.
    pub fn grounds(&mut self, world: &World, around: &dyn Around) -> Grounds {
        let now = self.now.fetch_add(1, Relaxed) + 1;
        if world.first::<Terrain>().is_none() {
            return Grounds::default();
        }
        let stamps: Vec<(Transform3D, &Stamp)> =
            world.all::<Stamp>().map(|(entity, stamp)| (world.global(entity), stamp)).collect();
        let mut all = Vec::new();
        for (entity, land) in world.all::<Terrain>() {
            let place = world.global(entity);
            if !place.is_finite() || place.basis.determinant().abs() < 1e-9 {
                continue;
            }
            let back = place.affine_inverse();
            let picture = land.picture.as_deref().and_then(|file| around.picture(file));
            // The same land without stamps, which take less time.
            let bare = Terrain { stamps: Vec::new(), solid: true, ..land.clone() };
            let base = part_of(&bare, &[picture.as_ref().map_or(0, |(_, hash)| *hash)]);
            let mut placed: Vec<Placed> = land.stamps.iter().cloned().map(Placed::still).collect();
            for (of, stamp) in &stamps {
                let within = back * *of;
                let far = real::hypot(land.size.x.into(), land.size.y.into()) + 200.;
                if !within.is_finite() || real::hypot(within.origin.x.into(), within.origin.z.into()) > far {
                    continue;
                }
                let along = within.basis * Vec3::RIGHT;
                let length = real::hypot(along.x.into(), along.z.into()).max(1e-9);
                placed.push(Placed {
                    stamp: (*stamp).clone(),
                    at: [within.origin.x.into(), within.origin.z.into()],
                    turn: [f64::from(along.x) / length, -f64::from(along.z) / length],
                    height: within.origin.y.into(),
                });
            }
            let mut hash = StateHash::new();
            hash.word(base);
            placed.iter().for_each(|one| one.hash_state(&mut hash));
            let hash = hash.finish();
            let field = self.fields.get(now, hash, || {
                let base = self.bases.get(now, base, || {
                    let made = Field::new(land, picture.as_ref().map(|(picture, _)| &**picture));
                    // `problems` tells why.
                    made.unwrap_or_else(|_| Field::new(&Terrain::default(), None).unwrap_or_else(|_| Field::empty()))
                });
                let mut field = Field::clone(&base);
                field.stamp(&placed);
                field
            });
            all.push(Ground { entity, place, field, hash, solid: land.solid, back });
        }
        Grounds(all)
    }

    /// What this entity stands on: its own terrain or top, that of who carries it, or the terrain below it.
    fn floor(
        &self,
        world: &World,
        entity: Entity,
        grounds: &Grounds,
        around: &dyn Around,
        reaches: Option<Vec2>,
    ) -> Option<(Transform3D, Option<Arc<Field>>, Vec2, u64)> {
        let of = |ground: &Ground| (ground.place, Some(ground.field.clone()), ground.field.size, ground.hash);
        let mut next = Some(entity);
        while let Some(one) = next {
            if let Some(ground) = grounds.of(one) {
                return Some(of(ground));
            }
            if let Some((size, high)) = around.top(world, one) {
                return Some((world.global(one).translated_local(Vec3::UP * f64::from(high)), None, size, 0));
            }
            next = world.parent(one);
        }
        let own = world.global(entity);
        if let Some(standing) = grounds.at(own.origin) {
            return grounds.of(standing.entity).map(of);
        }
        reaches.map(|size| (own, None, size, 0))
    }

    fn zone(world: &World, entity: Entity, place: Transform3D, radius: f64, size: Option<Vec2>, soft: f64) -> Zone {
        let own = world.global(entity);
        let to = own.affine_inverse() * place;
        let middle = place.affine_inverse() * own.origin;
        let flat = |v: Vec3| [f64::from(v.x), f64::from(v.z)];
        let half = size.map(|size| [f64::from(size.x) / 2., f64::from(size.y) / 2.]);
        let scale = f64::from(own.basis.get_scale().x.max(own.basis.get_scale().z))
            / f64::from(place.basis.get_scale().x.max(1e-6));
        Zone {
            to: [flat(to.basis * Vec3::RIGHT), flat(to.basis * Vec3::new(0., 0., 1.)), flat(to.origin)],
            middle: flat(middle),
            reach: half.map_or(radius, |[x, z]| real::hypot(x, z)) * scale,
            radius,
            half,
            soft,
        }
    }

    fn grow<T>(
        &self,
        world: &World,
        entity: Entity,
        grounds: &Grounds,
        around: &dyn Around,
        item: &dyn Reflect,
        (radius, area, limits, seed): (Option<f32>, Option<Vec2>, &Limits, u32),
        make: impl FnOnce(&Rules, u64) -> Arc<T>,
    ) -> Option<Grown<T>> {
        let reaches = area.or(radius.map(|radius| Vec2::splat(radius * 2.)));
        let (place, ground, size, land) = self.floor(world, entity, grounds, around, reaches)?;
        if !place.is_finite() || place.basis.determinant().abs() < 1e-9 {
            return None;
        }
        let zone = reaches.map(|_| {
            let radius = f64::from(radius.unwrap_or(0.));
            Self::zone(world, entity, place, radius, area, radius.min(6.) * 0.25)
        });
        let name = world.name(entity).unwrap_or_default();
        let clearings: Vec<Zone> = world
            .all::<Clearing>()
            .filter(|(_, one)| one.of.is_empty() || one.of.iter().any(|of| of == name))
            .map(|(there, one)| Self::zone(world, there, place, one.radius.into(), one.size, one.soft.into()))
            .collect();
        let mut words = vec![land, u64::from(size.x.to_bits()), size.y.to_bits().into()];
        for zone in zone.iter().chain(&clearings) {
            let half = zone.half.unwrap_or([-1.; 2]);
            let numbers = zone.to.iter().flatten().chain(&half).chain([&zone.radius, &zone.soft]);
            words.extend(numbers.map(|v| v.to_bits()));
        }
        let hash = part_of(item, &words);
        let floor = ground.as_deref().map_or(Floor::Level(size), Floor::Land);
        let what = make(&Rules { floor, limits, seed, zone, clearings: &clearings }, hash);
        Some(Grown { place, ground, size, hash, what })
    }

    /// The things of a scatter. `None` if there is no ground for it.
    pub fn things(
        &mut self,
        world: &World,
        entity: Entity,
        grounds: &Grounds,
        around: &dyn Around,
    ) -> Option<Grown<Vec<Thing>>> {
        let scatter = world.get::<Scatter>(entity)?;
        let own = (scatter.radius, scatter.area, &scatter.limits, scatter.seed);
        self.grow(world, entity, grounds, around, scatter, own, |rules, hash| {
            self.things.get(self.now.load(Relaxed), hash, || places(scatter, rules))
        })
    }
    /// Where the grass of a meadow is thick.
    pub fn cover(
        &mut self,
        world: &World,
        entity: Entity,
        grounds: &Grounds,
        around: &dyn Around,
    ) -> Option<Grown<Cover>> {
        let grass = world.get::<Grass>(entity)?;
        let own = (grass.radius, grass.area, &grass.limits, grass.seed);
        // Its colors do not move it.
        let part = Where { limits: grass.limits.clone(), seed: grass.seed };
        self.grow(world, entity, grounds, around, &part, own, |rules, hash| {
            self.covers.get(self.now.load(Relaxed), hash, || {
                let (columns, bytes) = cover(rules);
                Cover { columns, bytes }
            })
        })
    }

    /// What is wrong with the land as it is written.
    pub fn problems(&mut self, world: &World, around: &dyn Around) -> Vec<Fault> {
        let mut faults = Vec::new();
        for (entity, land) in world.all::<Terrain>() {
            let mut found: Vec<Fault> = problem(land).into_iter().collect();
            let picture = land.picture.as_deref().and_then(|file| around.picture(file));
            if land.picture.is_none() || picture.is_some() {
                found.extend(Field::new(land, picture.as_ref().map(|(picture, _)| &**picture)).err());
            }
            let label = world.label(entity);
            faults.extend(found.into_iter().map(|f| Fault { cause: format!("`{label}`: {}", f.cause), ..f }));
        }
        if world.first::<Scatter>().is_none() && world.first::<Grass>().is_none() {
            return faults;
        }
        let grounds = self.grounds(world, around);
        let bare = |label: &str, what: &str| {
            Fault::new(format!("`{label}` has {what} but no ground: no terrain, plane or box is at or below it"))
                .fix("put it on the entity of a terrain, attach it to one, or give it a `radius`")
        };
        for (entity, scatter) in world.all::<Scatter>() {
            let label = world.label(entity);
            let Some(grown) = self.things(world, entity, &grounds, around) else {
                faults.push(bare(&label, "a scatter"));
                continue;
            };
            let wanted = expected(scatter, grown.size);
            if wanted > MOST_THINGS as f64 * 0.9 {
                let fault = Fault::new(format!("`{label}` asks for {wanted:.0} things, and {MOST_THINGS} is the most"));
                faults.push(fault.fix("give a smaller `density` or `radius`; for a meadow take `grass`"));
            }
            if !scatter.prefabs.is_empty() && grown.what.len() > MOST_PREFABS {
                let cause =
                    format!("`{label}` has room for {} prefabs, and {MOST_PREFABS} is the most", grown.what.len());
                faults
                    .push(Fault::new(cause).fix("give a smaller `density`, or take `models` if they only stand there"));
            }
            if grown.what.is_empty() && wanted > 20. {
                let fault = Fault::new(format!("`{label}` finds no place for anything"));
                faults
                    .push(fault.fix("look at its `limits`: `slope`, `height`, `paths` and `clumps`, and at clearings"));
            }
        }
        for (entity, _) in world.all::<Grass>() {
            if self.cover(world, entity, &grounds, around).is_none() {
                faults.push(bare(&world.label(entity), "grass"));
            }
        }
        for (entity, clearing) in world.all::<Clearing>() {
            for name in &clearing.of {
                if world.find(name).is_none() {
                    let names: Vec<&str> = (world.all::<Scatter>().map(|(entity, _)| entity))
                        .chain(world.all::<Grass>().map(|(entity, _)| entity))
                        .filter_map(|entity| world.name(entity))
                        .collect();
                    let fault = Fault::new(format!(
                        "the clearing `{}` is for `{name}`, which is not there",
                        world.label(entity)
                    ));
                    faults.push(fault.fix(closest(name, names.into_iter())));
                }
            }
        }
        faults
    }
}

/// What decides where grass grows.
#[derive(Clone, Debug, PartialEq, Reflect)]
struct Where {
    limits: Limits,
    seed: u32,
}

/// The entity stands on the terrain below it, whatever height is written, so that nobody has to know the heights.
/// What moves by itself, with a `body` or a `character`, is only put there once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct OnGround {
    /// Above the ground, in metres.
    pub offset: f32,
    /// 0 stands upright, 1 lies along the slope.
    #[reflect(min = 0, max = 1)]
    pub lean: f32,
    /// Whether something that moves by itself was put there.
    #[reflect(memory)]
    pub done: bool,
}

/// On a scatter with `prefabs`: what has grown its entities. And on each of them, so that they are found again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, Component)]
pub struct Planted {
    #[reflect(memory)]
    pub hash: u64,
}

/// The most entities that one scatter makes of `prefabs`.
pub const MOST_PREFABS: usize = 1000;

/// Give each scatter with `prefabs` its entities, as parts of it. They only come again when the land or the scatter
/// has changed, so what a game has removed stays away. `make` spawns a prefab by its name.
pub fn plant(
    world: &mut World,
    store: &mut Store,
    around: &dyn Around,
    mut make: impl FnMut(&mut World, &str, Transform) -> Option<Entity>,
) {
    let all: Vec<Entity> = world.all::<Scatter>().filter(|(_, one)| !one.prefabs.is_empty()).map(|(e, _)| e).collect();
    let bare: Vec<Entity> = (world.all::<Planted>().map(|(entity, _)| entity))
        .filter(|entity| world.has::<Scatter>(*entity) && !all.contains(entity))
        .collect();
    if all.is_empty() && bare.is_empty() {
        return;
    }
    let grounds = store.grounds(world, around);
    for entity in all.into_iter().chain(bare) {
        let grown = store.things(world, entity, &grounds, around);
        let Some(scatter) = world.get::<Scatter>(entity).cloned() else { continue };
        let grown = grown.filter(|_| !scatter.prefabs.is_empty());
        let hash = grown.as_ref().map_or(0, |grown| grown.hash);
        if world.get::<Planted>(entity).map_or(0, |known| known.hash) == hash {
            continue;
        }
        let old = world.children(entity).iter().copied().filter(|child| world.has::<Planted>(*child));
        for child in old.collect::<Vec<_>>() {
            world.despawn(child);
        }
        world.insert(entity, Planted { hash });
        let Some(grown) = grown else { continue };
        let to = world.global(entity).affine_inverse() * grown.place;
        for thing in grown.what.iter().take(MOST_PREFABS) {
            let place = to * thing.place();
            let place = Transform {
                position: place.origin,
                rotation: place.basis.get_rotation_quaternion(),
                scale: place.basis.get_scale(),
            };
            if let Some(made) = make(world, &scatter.prefabs[thing.kind as usize], place)
                && world.attach(made, Some(entity)).is_ok()
            {
                world.insert(made, Planted { hash });
            }
        }
    }
}

/// Put everything with [`OnGround`] where the ground is. `low` tells how far the lowest point of an entity is below its
/// position, and `moves` whether it moves by itself.
pub fn stand(
    world: &mut World,
    grounds: &Grounds,
    low: impl Fn(&World, Entity) -> f32,
    moves: impl Fn(&World, Entity) -> bool,
) {
    let mut news = Vec::new();
    for (entity, own) in world.all::<OnGround>() {
        let once = moves(world, entity);
        let Some(place) = world.get::<Transform>(entity).filter(|_| !(once && own.done)) else { continue };
        let above = world.parent(entity).map(|parent| world.global(parent));
        let there = above.map_or(place.position, |above| above * place.position);
        let Some(ground) = grounds.at(there) else { continue };
        let up = Vec3::UP * (1. - f64::from(own.lean)) + ground.normal * f64::from(own.lean);
        let target = ground.at + up.normalized() * f64::from(low(world, entity) + own.offset);
        // Only up and down. A leaning thing would else creep along the slope.
        let target = Vec3::new(
            there.x,
            if own.lean > 0. { target.y } else { ground.at.y + low(world, entity) + own.offset },
            there.z,
        );
        let mut new = *place;
        new.position = above.map_or(target, |above| above.affine_inverse() * target);
        if own.lean > 0. {
            let turned = above.map_or(place.rotation, |above| above.basis.get_rotation_quaternion() * place.rotation);
            let own_up = turned * Vec3::UP;
            let level = agentengine_core::Quat::from_vectors(own_up, up.normalized()) * turned;
            let local = above.map_or(level, |above| above.basis.get_rotation_quaternion().inverse() * level);
            if local.angle_to(place.rotation) > 1e-4 {
                new.rotation = local.normalized();
            }
        }
        if (new.position - place.position).length() < 1e-5 {
            new.position = place.position;
        }
        if new != *place || once {
            news.push((entity, new, once));
        }
    }
    for (entity, new, once) in news {
        if let Some(place) = world.get_mut::<Transform>(entity).filter(|place| **place != new) {
            *place = new;
        }
        if once && let Some(own) = world.get_mut::<OnGround>(entity) {
            own.done = true;
        }
    }
}

/// All solid things of a scatter as one shape for the physics, seen from the entity of the scatter. `forms` has one
/// block for each kind.
pub fn blocks(grown: &Grown<Vec<Thing>>, forms: &[Block], seen_from: Transform3D) -> Block {
    let to = seen_from.affine_inverse() * grown.place;
    let mut all = Block::default();
    for thing in grown.what.iter() {
        let place = to * thing.place();
        let Some(form) = forms.get(thing.kind as usize) else { continue };
        let first = all.points.len() as u32;
        all.points.extend(form.points.iter().map(|point| place * *point));
        all.triangles.extend(form.triangles.iter().map(|corners| corners.map(|corner| corner + first)));
    }
    all
}
