//! Things in the scene: what floats above the ground or lies in it, what somebody can walk through, and surfaces that
//! flicker because they lie in the same place.
use super::eye::belongs;
use super::solid::{Asked, Solids};
use super::text::whole;
use super::{Flaw, Flaws, Topic};
use crate::Water;
use crate::game::Game;
use crate::host::Host;
use crate::inspect::Seen;
use crate::look::{Light, Material};
use crate::motion::record::figures;
use crate::picture::Shot;
#[cfg(feature = "physics")]
use crate::rig::with_physics;
use crate::stage::Item;
use crate::surface::Sway;
use crate::view::Eye;
use agentengine_core::{Aabb, Result, Vec2, Vec3};
use agentengine_world::{Entity, World};
use std::collections::BTreeMap;
#[cfg(feature = "physics")]
use std::collections::BTreeSet;

/// Metres between a thing and the ground: less is hardly seen, and more is meant.
const GAP: std::ops::Range<f64> = 0.04..0.7;
/// So many things are looked at in one picture, and one thing so often.
const MOST: usize = 60;
const LOOKS: u32 = 4;

#[derive(Default)]
pub struct Grounds {
    /// Where everything was in the picture before.
    before: BTreeMap<Entity, Vec3>,
    /// How often something was looked at.
    looks: BTreeMap<Entity, u32>,
    /// What stands in the way, and is known to be solid or not.
    #[cfg(feature = "physics")]
    judged: BTreeSet<Entity>,
    /// Pictures that were drawn twice to find what flickers.
    twice: u32,
}

/// Things that belong together, by the entity that all of them hang on.
struct Thing {
    root: Entity,
    around: Aabb,
    visible: u32,
    rect: [f32; 4],
    parts: Vec<usize>,
}

fn things(world: &World, items: &[Item], seen: &[Seen]) -> Vec<Thing> {
    let mut all: BTreeMap<Entity, Thing> = BTreeMap::new();
    for (i, (item, seen)) in items.iter().zip(seen).enumerate() {
        let mut root = item.entity;
        while let Some(above) = world.parent(root) {
            root = above;
        }
        let one = all.entry(root).or_insert(Thing {
            root,
            around: item.around(),
            visible: 0,
            rect: [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
            parts: Vec::new(),
        });
        one.around = one.around.merge(item.around());
        one.visible += seen.visible;
        if seen.covered > 0 {
            let (a, b) = (one.rect, seen.rect);
            one.rect = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
        }
        one.parts.push(i);
    }
    all.into_values().collect()
}

/// The lowest points of a thing, not more than some, far from each other.
fn feet(solids: &Solids, thing: &Thing) -> Vec<Vec3> {
    let low = thing.around.position.y + (thing.around.size.y * 0.02).clamp(0.005, 0.03);
    let lowest = solids.points_below(&thing.parts, low);
    let mut picked: Vec<Vec3> = Vec::new();
    // Whoever is farthest from all others comes next.
    while picked.len() < 5 {
        let far = |point: &Vec3| picked.iter().map(|other| (*point - *other).length()).fold(f64::MAX, f64::min);
        let Some(next) = lowest.iter().copied().max_by(|a, b| far(a).total_cmp(&far(b))) else { break };
        if picked.iter().any(|other| (next - *other).length() < 0.05) {
            break;
        }
        picked.push(next);
    }
    picked
}

impl Grounds {
    /// Look at everything that stands still since the last look and is near enough to be seen well.
    pub fn look<G: Game>(
        &mut self,
        host: &Host<G>,
        solids: &Solids,
        eye: &Eye,
        seen: &[Seen],
        player: Option<Entity>,
        flaws: &mut Flaws,
    ) {
        let Some(world) = host.session.world() else { return };
        let stage = &host.composer.stage;
        let tick = host.session.tick.0;
        let figures = figures(world);
        let is_figure = |entity: Entity| figures.iter().any(|(one, walks)| *one == entity || *walks == entity);
        let all = things(world, &stage.items, seen);
        let mut wanted: Vec<(&Thing, Vec<Vec3>)> = Vec::new();
        for thing in &all {
            let old = self.before.insert(thing.root, thing.around.position);
            let still = old.is_some_and(|old| (old - thing.around.position).length() < 1e-4);
            // What is so small, or is made to be found, floats because it is meant to.
            let size = thing.around.size;
            let small = size.x.max(size.z) < 0.4 || size.y < 0.05;
            if !still || small || thing.visible < 12 || wanted.len() >= MOST {
                continue;
            }
            // Another picture may show it better, but not every one.
            let looks = self.looks.entry(thing.root).or_default();
            if *looks >= LOOKS {
                continue;
            }
            *looks += 1;
            if thing.parts.iter().any(|i| is_figure(stage.items[*i].entity)) || is_figure(thing.root) {
                continue;
            }
            let entities: Vec<Entity> = thing.parts.iter().map(|i| stage.items[*i].entity).collect();
            if is_meant(world, thing.root, &entities) || size.x.max(size.z) > 14. {
                continue;
            }
            wanted.push((thing, feet(solids, thing)));
        }
        // All feet at once, for the ground can have very many triangles.
        let asked: Vec<(usize, Vec3)> =
            wanted.iter().enumerate().flat_map(|(i, (_, feet))| feet.iter().map(move |foot| (i, *foot))).collect();
        let from: Vec<Asked> =
            asked.iter().map(|(_, foot)| Asked { from: *foot + Vec3::UP * 0.02, depth: 3.02 }).collect();
        let heights = solids.grounds(&from, &|i, owner| {
            let other = stage.items[owner].entity;
            belongs(world, other, wanted[asked[i].0].0.root) || is_figure(other) || world.has::<Water>(other)
        });
        // From its top down: how deep it is in the ground.
        let tops: Vec<Asked> = wanted
            .iter()
            .map(|(thing, _)| {
                let (middle, high) = (thing.around.get_center(), f64::from(thing.around.size.y));
                Asked { from: middle + Vec3::UP * (high * 0.5), depth: high }
            })
            .collect();
        let depths = solids.grounds(&tops, &|i, owner| {
            let other = stage.items[owner];
            // Only what is ground all around it.
            let size = other.around().size;
            let small = size.x.min(size.z) < 5. || world.has::<Water>(other.entity);
            belongs(world, other.entity, wanted[i].0.root) || is_figure(other.entity) || small
        });
        for ((thing, _), height) in wanted.iter().zip(&depths) {
            let (low, high) = (f64::from(thing.around.position.y), f64::from(thing.around.size.y));
            let out = height.map_or(high, |height| low + high - height);
            // A post or a rock goes into the ground, but most of it can be seen.
            if high > 0.3 && out < high * 0.3 && out < 0.5 {
                let label = world.label(thing.root);
                let what =
                    format!("only {:.0} cm of `{label}` stick out of the ground, of {:.0}", out * 100., high * 100.);
                flaws.add(
                    Flaw::new(Topic::World, "sinks", 0.4, 0.55)
                        .of(label)
                        .at(tick, Some(whole(thing.rect)))
                        .what(what)
                        .fix(format!("if it is not meant to be buried, put it higher by {:.2}", high - out)),
                );
            }
        }
        for (i, (thing, feet)) in wanted.iter().enumerate() {
            let own = asked.iter().zip(&heights).filter(|((thing, _), _)| *thing == i);
            let gaps: Vec<f64> = own.filter_map(|((_, foot), height)| Some(foot.y() - (*height)?)).collect();
            let least = gaps.iter().copied().fold(f64::MAX, f64::min);
            // One that hangs or leans touches something beside it.
            let near = thing.around.grow(0.05);
            let touches = all.iter().any(|other| {
                other.root != thing.root
                    && other.around.intersects(near)
                    && other.around.end().y > thing.around.position.y + 0.02
            });
            if gaps.is_empty() || gaps.len() < feet.len() || !GAP.contains(&least) || touches {
                self.looks.insert(thing.root, LOOKS);
            } else if feet.iter().any(|foot| shows_gap(host, eye, thing.root, *foot, least)) {
                self.looks.insert(thing.root, LOOKS);
                let label = world.label(thing.root);
                flaws.add(
                    Flaw::new(Topic::World, "floats", 0.42, 0.75)
                        .of(label.clone())
                        .at(tick, Some(whole(thing.rect)))
                        .what(format!("`{label}` floats {:.0} cm above the ground, and nothing holds it", least * 100.))
                        .fix(format!("put it lower by {least:.2}, or ask `input.ground` where the ground is")),
                );
            }
        }
        let Some(player) = player else { return };
        self.walks_through(host, solids, world, player, &all, flaws);
    }

    /// Things in the way of the player that have no collider.
    fn walks_through<G: Game>(
        &mut self,
        host: &Host<G>,
        solids: &Solids,
        world: &World,
        player: Entity,
        all: &[Thing],
        flaws: &mut Flaws,
    ) {
        #[cfg(feature = "physics")]
        {
            use super::eye::is_strewn;
            use crate::physics::{Character, Filter, Physics};
            use agentengine_animation::Attached;
            let stage = &host.composer.stage;
            let tick = host.session.tick.0;
            if !world.has::<Character>(player) {
                return;
            }
            let feet = world.global(player).origin;
            let body = feet + Vec3::UP * 0.9;
            let own = |entity: Entity| belongs(world, entity, player);
            let soft = |entity: Entity| {
                // What somebody holds or wears goes where they go.
                world.has::<Attached>(entity)
                    || is_strewn(world, entity)
                    || world.has::<Sway>(entity)
                    || world.get::<Material>(entity).is_some_and(|one| one.cut > 0.)
            };
            if let Some(around) =
                solids.inside(body, 0.75, &|one| own(one) || soft(one) || is_taken(world, one) || is_solid(world, one))
                && self.judged.insert(around)
            {
                let label = world.label(around);
                flaws.add(
                    Flaw::new(Topic::World, "no collider", 0.6, 0.9)
                        .of(label.clone())
                        .at(tick, None)
                        .what(format!("`{}` walks through `{label}`", world.label(player)))
                        .fix("give it `solid = {}`, or a `collider` of its own"),
                );
            }
            let mut told = Vec::new();
            with_physics(&host.session.state.game, |physics: Option<&Physics>| {
                // On a title page it often waits, and knows of nothing yet.
                let Some(physics) = physics.filter(|one| one.closest(body, 4., &Filter::all()).is_some()) else {
                    return;
                };
                for thing in all {
                    let (low, size) = (thing.around.position, thing.around.size);
                    let middle = thing.around.get_center();
                    let away = Vec3::new(middle.x - feet.x, 0., middle.z - feet.z).length();
                    let in_the_way = size.x.min(size.z) >= 0.3
                        && size.x.max(size.z) < 14.
                        && low.y < feet.y + 0.5
                        && thing.around.end().y > feet.y + 0.7
                        && low.y > feet.y - 1.5;
                    let known = self.judged.contains(&thing.root);
                    if !in_the_way || away > 14. || thing.visible < 40 || own(thing.root) || known {
                        continue;
                    }
                    let parts = || thing.parts.iter().map(|i| stage.items[*i].entity);
                    if parts()
                        .chain([thing.root])
                        .any(|one| soft(one) || world.has::<Character>(one) || is_taken(world, one))
                    {
                        continue;
                    }
                    let at = Vec3::new(middle.x, feet.y + 0.6, middle.z);
                    self.judged.insert(thing.root);
                    // An arch or a house is not closed around its middle.
                    let open = || solids.inside(at, 0.7, &|one| !belongs(world, one, thing.root)).is_none();
                    if physics.closest(at, 0.35, &Filter::all()).is_none() && !open() {
                        told.push((world.label(thing.root), whole(thing.rect)));
                    }
                }
            });
            for (label, rect) in told {
                flaws.add(
                    Flaw::new(Topic::World, "no collider", 0.45, 0.8)
                        .of(label.clone())
                        .at(tick, Some(rect))
                        .what(format!("`{label}` stands in the way, but one walks through it: it has no collider"))
                        .fix("give it `solid = {}`, or a `collider` of its own"),
                );
            }
        }
        #[cfg(not(feature = "physics"))]
        let _ = (self, host, solids, world, player, all, flaws);
    }

    /// Two surfaces in one place take turns with each step of the camera. So the picture is drawn once more from a
    /// place beside it that nobody would notice, and where the two differ much, a look at the scene says what lies
    /// there.
    pub fn flickers<G: Game>(&mut self, host: &mut Host<G>, shot: &Shot, flaws: &mut Flaws) -> Result<()> {
        if self.twice >= 3 {
            return Ok(());
        }
        self.twice += 1;
        let first = host.compose(shot)?;
        let Some(eye) = first.eye else { return Ok(()) };
        let before = host.develop(first)?;
        let mut second = host.compose(shot)?;
        if let Some(eye) = &mut second.eye {
            eye.place.origin += eye.place.basis.column(0).normalized() * 0.002 + eye.place.basis.column(1) * 0.001;
        }
        let after = host.develop(second)?;
        let (w, h) = (before.width as usize, before.height as usize);
        const CELL: usize = 24;
        let columns = w.div_ceil(CELL);
        let mut cells: Vec<Vec<Vec2>> = vec![Vec::new(); columns * h.div_ceil(CELL)];
        for (i, (a, b)) in before.rgba.as_chunks::<4>().0.iter().zip(after.rgba.as_chunks::<4>().0).enumerate() {
            if (0..3).any(|k| a[k].abs_diff(b[k]) > 14) {
                let (x, y) = (i % w, i / w);
                cells[y / CELL * columns + x / CELL].push(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            }
        }
        let mut worst: Vec<&Vec<Vec2>> = cells.iter().filter(|cell| cell.len() >= 24).collect();
        worst.sort_by_key(|cell| std::cmp::Reverse(cell.len()));
        let Some(world) = host.session.world() else { return Ok(()) };
        let tick = host.session.tick.0;
        // Where something stands on the ground the two are at one place too, but only along a line.
        const ASKED: usize = 5;
        for cell in worst.into_iter().take(12) {
            let mut pairs: BTreeMap<[String; 2], Vec<Vec2>> = BTreeMap::new();
            for at in (0..ASKED).map(|i| cell[i * (cell.len() - 1) / (ASKED - 1)]) {
                let hits = crate::inspect::pick(&host.composer.stage, world, &eye, shot.size, at);
                let far = |i: usize| hits.get(i).and_then(|hit| hit["distance"].as_f64());
                let (Some(near), Some(next)) = (far(0), far(1)) else { continue };
                // The depth of a picture tells less apart the further something is away.
                if next - near < 0.0003 * near.max(1.) {
                    let mut pair = [0, 1].map(|i| hits[i]["entity"].as_str().unwrap_or_default().to_owned());
                    pair.sort();
                    pairs.entry(pair).or_default().push(at);
                }
            }
            let Some(([a, b], places)) = pairs.into_iter().max_by_key(|(_, places)| places.len()) else { continue };
            if places.len() * 5 < ASKED * 3 {
                continue;
            }
            let at = places[places.len() / 2];
            let (x, y) = (at.x as i32, at.y as i32);
            flaws.add(
                Flaw::new(Topic::World, "flickers", 0.5, 0.85)
                    .of(a.clone())
                    .at(tick, Some([x - 24, y - 24, 48, 48]))
                    .what(format!(
                        "`{a}` and `{b}` have surfaces in the same place, and they flicker when the camera moves"
                    ))
                    .fix("move one of them by a centimetre, or cut away what lies below"),
            );
        }
        Ok(())
    }
}

/// Whether somebody can see the air between the lowest point of a thing and the ground.
fn shows_gap<G: Game>(host: &Host<G>, eye: &Eye, thing: Entity, foot: Vec3, gap: f64) -> bool {
    let Some(world) = host.session.world() else { return false };
    let size = Vec2::new(host.size[0] as f32, host.size[1] as f32);
    let place = |down: f64| eye.project(foot - Vec3::UP * down, size);
    let (Some(edge), Some(below)) = (place(0.), place(gap)) else { return false };
    let inside = |at: Vec2| at.x >= 0. && at.y >= 0. && at.x < size.x && at.y < size.y;
    if (below - edge).length() < 3. || !inside(edge) || !inside(below) {
        return false;
    }
    // Nothing in front of it.
    let hits = crate::inspect::pick(&host.composer.stage, world, eye, host.size, edge + Vec2::new(0., -1.5));
    let own = |hit: &agentengine_reflect::Value| {
        let name = hit["entity"].as_str().unwrap_or_default();
        world.find(name).is_some_and(|one| belongs(world, one, thing))
    };
    hits.first().is_some_and(own)
}

/// Whether it is there to be taken, as far as somebody can tell who does not know the game: nobody runs against a coin.
#[cfg(feature = "physics")]
fn is_taken(world: &World, entity: Entity) -> bool {
    const WORDS: [&str; 6] = ["pickup", "pick_up", "coin", "loot", "collectible", "item"];
    let sensor = world.get::<crate::physics::Collider>(entity).is_some_and(|one| one.sensor);
    sensor || world.component_names(entity).iter().any(|name| WORDS.contains(name))
}

/// Whether it is solid somewhere, it or what it is a part of: the crown of a tree is not, and its trunk is.
#[cfg(feature = "physics")]
fn is_solid(world: &World, entity: Entity) -> bool {
    let mut whole = entity;
    while let Some(above) = world.parent(whole) {
        whole = above;
    }
    let mut open = vec![whole];
    while let Some(one) = open.pop() {
        if world.component_names(one).iter().any(|name| ["solid", "collider"].contains(name)) {
            return true;
        }
        open.extend(world.children(one));
    }
    false
}

/// Whether it hovers on purpose: things to pick up, lamps, and what turns or swings.
fn is_meant(world: &World, root: Entity, entities: &[Entity]) -> bool {
    let all = || entities.iter().copied().chain([root]);
    if all().any(|one| world.has::<Light>(one) || world.has::<Sway>(one)) {
        return true;
    }
    if all()
        .filter_map(|one| world.get::<Material>(one))
        .any(|one| one.energy > 1. && one.emission.r + one.emission.g + one.emission.b > 0.1)
    {
        return true;
    }
    #[cfg(feature = "physics")]
    if all().filter_map(|one| world.get::<crate::physics::Collider>(one)).any(|one| one.sensor) {
        return true;
    }
    false
}
